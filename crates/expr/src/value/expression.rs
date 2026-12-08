//! Connected value builtins and expression traversal using borrowed C storage.
use super::*;
pub use crate::value::expr_types::{DictWatcher, Partial};
pub mod evaluator;
pub mod text;
use crate::grapheme::reovim_cluster_len;
// Cache addresses only: callbacks may replace values, but the C variable slots
// remain at fixed addresses. Nested kernels share a frame; reentrant exports
// receive a fresh frame and never retain a Rust reference to mutable values.
pub(crate) struct ExpressionFrame {
    pub(crate) variables: [std::cell::Cell<*mut Value>; 2],
}
impl ExpressionFrame {
    #[inline(always)]
    fn did_emsg(&self) -> *mut i32 {
        crate::startup::globals_retired::did_emsg.get().cast()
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
            // SAFETY: host services are separate from mutable argument/container storage.
            unsafe {
                let frame = ExpressionFrame {
                    variables: [std::cell::Cell::new(ptr::null_mut()), std::cell::Cell::new(ptr::null_mut())],
                };
                $name(&frame, $($arg),*)
            }
        }
    };
    (entry $c_name:literal, $entry:ident, $name:ident, ($host:ident $(, $arg:ident: $ty:ty)*) -> $ret:ty, $body:block) => {
        #[allow(clippy::too_many_arguments, unused_variables)]
        unsafe fn $name($host: &ExpressionFrame, $($arg: $ty),*) -> $ret $body
        /// # Safety
        /// Retains Neovim's C expression entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry($($arg: $ty),*) -> $ret {
            // SAFETY: static host services are separate from mutable argument/container storage.
            unsafe {
                let frame = ExpressionFrame {
                    variables: [std::cell::Cell::new(ptr::null_mut()), std::cell::Cell::new(ptr::null_mut())],
                };
                $name(&frame, $($arg),*)
            }
        }
    };
}
pub mod executor;
#[inline]
fn is_valid_typed_arg(kind: i32, number_val: i64, mask: u32, bool_number: bool) -> bool {
    (mask & (1 << kind)) != 0 && (!bool_number || kind != NUMBER || matches!(number_val, 0 | 1))
}
fn argument<const MASK: u32, const BOOL_NUMBER: bool>(
    tv: &Value,
    idx: i32,
    message: &core::ffi::CStr,
) -> i32 {
    let number_val = if tv.kind == NUMBER {
        // SAFETY: `tv.kind == NUMBER` guarantees `tv.data.number` is the active union member.
        unsafe { tv.data.number }
    } else {
        0
    };
    if is_valid_typed_arg(tv.kind, number_val, MASK, BOOL_NUMBER) {
        1
    } else {
        // SAFETY: `message` is a NUL-terminated `%d` format literal on the main thread.
        unsafe {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(
                message.as_ptr().cast(),
                idx + 1,
            );
        }
        0
    }
}
expression!(tv_check_for_blob_arg, reovim_tv_check_for_blob_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ 1 << BLOB }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1238: Blob required for argument %d")
});
expression!(tv_check_for_bool_arg, reovim_tv_check_for_bool_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ (1 << BOOL) | (1 << NUMBER) }, true>(unsafe { &*args.add(idx as usize) }, idx, c"E1212: Bool required for argument %d")
});
expression!(tv_check_for_dict_arg, reovim_tv_check_for_dict_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ 1 << DICT }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1206: Dictionary required for argument %d")
});
expression!(tv_check_for_float_or_nr_arg, reovim_tv_check_for_float_or_nr_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ (1 << FLOAT) | (1 << NUMBER) }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1219: Float or Number required for argument %d")
});
expression!(tv_check_for_list_arg, reovim_tv_check_for_list_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ 1 << LIST }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1211: List required for argument %d")
});
expression!(tv_check_for_list_or_blob_arg, reovim_tv_check_for_list_or_blob_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ (1 << LIST) | (1 << BLOB) }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1226: List or Blob required for argument %d")
});
expression!(tv_check_for_number_arg, reovim_tv_check_for_number_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ 1 << NUMBER }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1210: Number required for argument %d")
});
expression!(tv_check_for_string_arg, reovim_tv_check_for_string_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ 1 << STRING }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1174: String required for argument %d")
});
expression!(tv_check_for_string_or_func_arg, reovim_tv_check_for_string_or_func_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ (1 << STRING) | (1 << FUNC) | (1 << PARTIAL) }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1256: String or function required for argument %d")
});
expression!(tv_check_for_string_or_list_arg, reovim_tv_check_for_string_or_list_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ (1 << STRING) | (1 << LIST) }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1222: String or List required for argument %d")
});
expression!(tv_check_for_string_or_list_or_blob_arg, reovim_tv_check_for_string_or_list_or_blob_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ (1 << STRING) | (1 << LIST) | (1 << BLOB) }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1252: String, List or Blob required for argument %d")
});
expression!(tv_check_for_string_or_number_arg, reovim_tv_check_for_string_or_number_arg, (_e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: `args.add(idx)` points to a live argument in the builtin call frame.
    argument::<{ (1 << STRING) | (1 << NUMBER) }, false>(unsafe { &*args.add(idx as usize) }, idx, c"E1220: String or Number required for argument %d")
});
expression!(tv_check_for_opt_bool_arg, reovim_tv_check_for_opt_bool_arg, (e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: optional argument slot is initialized, including the UNKNOWN terminator.
    unsafe { if (*args.add(idx as usize)).kind == UNKNOWN { 1 } else { tv_check_for_bool_arg(e, args, idx) } }
});
expression!(tv_check_for_nonempty_string_arg, reovim_tv_check_for_nonempty_string_arg, (e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: type validation precedes union access and preserves the first diagnostic.
    unsafe {
        if tv_check_for_string_arg(e, args, idx) == 0 { return 0; }
        let tv = args.add(idx as usize);
        if (*tv).data.string.is_null() || *(*tv).data.string == 0 { crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(c"E1175: Non-empty string required for argument %d".as_ptr().cast(), idx + 1); 0 } else { 1 }
    }
});
expression!(tv_check_for_nonnull_dict_arg, reovim_tv_check_for_nonnull_dict_arg, (e, args: *const Value, idx: i32) -> i32, {
    // SAFETY: type validation precedes union access and preserves the first diagnostic.
    unsafe {
        if tv_check_for_dict_arg(e, args, idx) == 0 { return 0; }
        let tv = args.add(idx as usize);
        if (*tv).data.dict.is_null() { crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(c"E1297: Non-NULL Dictionary required for argument %d".as_ptr().cast(), idx + 1); 0 } else { 1 }
    }
});
expression!(tv_check_num, reovim_tv_check_num, (e, tv: *const Value) -> bool, {
    // SAFETY: only initialized type metadata and the borrowed diagnostic table are read.
    unsafe {
        if matches!((*tv).kind, NUMBER | BOOL | SPECIAL | STRING) { true }
        else { (crate::value::typval_retired::reovim_value_message)(*crate::value::host::num_errors().add((*tv).kind as usize)); false }
    }
});
expression!(tv_check_str, reovim_tv_check_str, (e, tv: *const Value) -> bool, {
    // SAFETY: initialized type metadata indexes the original host diagnostic table.
    unsafe {
        if matches!((*tv).kind, NUMBER | BOOL | SPECIAL | STRING | FLOAT) { true }
        else { (crate::value::typval_retired::reovim_value_message)(*crate::value::host::str_errors().add((*tv).kind as usize)); false }
    }
});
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
expression!(tv_check_str_or_nr, reovim_tv_check_str_or_nr, (e, tv: *const Value) -> bool, {
    // SAFETY: branch-specific original messages are translated by the existing C service.
    unsafe {
        match tv_check_str_or_nr_error((*tv).kind) {
            Ok(()) => true,
            Err(Some(message)) => {
                (crate::value::typval_retired::reovim_value_message)(message.as_ptr().cast());
                false
            }
            Err(None) => {
                (crate::value::typval_retired::reovim_value_string_error)(
                    crate::value::host::intern_error(),
                    c"tv_check_str_or_nr(UNKNOWN)".as_ptr().cast(),
                );
                false
            }
        }
    }
});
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
expression!(value_check_lock, reovim_value_check_lock, (e, lock: i32, name: *const u8, name_len: usize) -> bool, {
    // SAFETY: translate/length services are called only on the original error path.
    unsafe {
        let Some(fmt) = classify_lock_error(lock, !name.is_null()) else {
            return false;
        };
        if name.is_null() {
            (crate::value::typval_retired::reovim_value_message)(fmt.as_ptr().cast());
        } else {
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
        true
    }
});
expression!(tv_check_lock, reovim_tv_check_lock, (e, tv: *const Value, name: *const u8, len: usize) -> bool, {
    // SAFETY: active nullable container pointer is checked before its lock is read.
    unsafe {
        let lock = match (*tv).kind {
            BLOB if !(*tv).data.blob.is_null() => (*(*tv).data.blob).lock,
            LIST if !(*tv).data.list.is_null() => (*(*tv).data.list).lock,
            DICT if !(*tv).data.dict.is_null() => (*(*tv).data.dict).lock,
            _ => 0,
        };
        value_check_lock(e, (*tv).lock, name, len) || (lock != 0 && value_check_lock(e, lock, name, len))
    }
});
expression!(tv_get_lnum, reovim_tv_get_lnum, (e, tv: *const Value) -> i32, {
    // SAFETY: error counter is sampled around conversion before resolving a symbolic position.
    unsafe {
        let before = *e.did_emsg(); let mut line = value_number(tv, ptr::null_mut()) as i32;
        if line <= 0 && before == *e.did_emsg() && (*tv).kind != NUMBER {
            let resolved = crate::value::expression::evaluator::retired::hosts::reovim_expression_line_position(tv); if resolved != i64::MIN { line = resolved as i32; }
        }
        line
    }
});
expression!(tv_get_lnum_buf, reovim_tv_get_lnum_buf, (e, tv: *const Value, buf: *const c_void) -> i32, {
    // SAFETY: '$' requires a terminated two-byte string; opaque buffer metadata remains host-owned.
    unsafe {
        if (*tv).kind == STRING && !(*tv).data.string.is_null() && *(*tv).data.string == b'$' && *(*tv).data.string.add(1) == 0 && !buf.is_null() {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_line_count(buf) as i32
        } else { value_number(tv, ptr::null_mut()) as i32 }
    }
});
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
unsafe fn cluster(_e: &ExpressionFrame, p: *const u8) -> usize {
    // SAFETY: terminated cluster with the original borrowed break rules and current option values.
    unsafe {
        // ASCII pairs are one cluster except CRLF. A NUL needs no next-byte read.
        if *p < 0x80 && (*p == 0 || (*p.add(1) < 0x80 && !(*p == b'\r' && *p.add(1) == b'\n'))) {
            return 1;
        }
        reovim_cluster_len(
            p,
            0,
            false,
            crate::value::expression::evaluator::retired::hosts::utf8proc_grapheme_break_stateful,
            *crate::startup::globals_retired::p_arshape
                .get()
                .cast_const()
                .cast::<i32>()
                != 0
                && *crate::startup::globals_retired::p_tbidi
                    .get()
                    .cast_const()
                    .cast::<i32>()
                    == 0,
        ) as usize
    }
}
expression!(char_idx2byte, reovim_char_idx2byte, (e, s: *const u8, len: usize, idx: i64) -> isize, {
    // SAFETY: terminated string and its known length; backward head lookup stays within the same allocation.
    unsafe {
        let mut n = idx; let mut byte = if n < 0 { len } else { 0 };
        if n >= 0 { while n > 0 && byte < len { byte += cluster(e, s.add(byte)); n -= 1; } }
        else {
            while n < 0 && byte > 0 { byte -= 1; byte -= crate::value::expression::evaluator::retired::hosts::utf_head_off(s, s.add(byte)) as usize; n += 1; }
            if n < 0 { return -1; }
        }
        byte as isize
    }
});
expression!(char_from_string, reovim_char_from_string, (e, s: *const u8, idx: i64) -> *mut u8, {
    // SAFETY: NULL remains NULL; duplicate only the selected live terminated cluster.
    unsafe {
        if s.is_null() { return ptr::null_mut(); }
        let len = garray::string_len(s); let mut n = idx;
        if idx < 0 {
            let mut chars = 0i32; let mut byte = 0;
            while byte < len { byte += cluster(e, s.add(byte)); chars = chars.wrapping_add(1); }
            n = i64::from(chars).wrapping_add(idx); if n < 0 { return ptr::null_mut(); }
        }
        let mut byte = 0;
        while n > 0 && byte < len { byte += cluster(e, s.add(byte)); n -= 1; }
        if byte >= len { ptr::null_mut() } else { duplicate(s.add(byte), cluster(e, s.add(byte))) }
    }
});
expression!(string_slice, reovim_string_slice, (e, s: *const u8, first: i64, last: i64, exclusive: bool) -> *mut u8, {
    // SAFETY: indices normalize before borrowing the live substring; allocations remain host-owned.
    unsafe {
        if s.is_null() { return ptr::null_mut(); }
        let len = garray::string_len(s);
        let start = char_idx2byte(e, s, len, first).max(0) as usize;
        let mut end = if (last == -1 && !exclusive) || last == i64::MAX { len as isize }
                      else { char_idx2byte(e, s, len, last) };
        if !((last == -1 && !exclusive) || last == i64::MAX) && !exclusive && end >= 0 && (end as usize) < len { end += cluster(e, s.add(end as usize)) as isize; }
        if start >= len || end <= start as isize { ptr::null_mut() } else { duplicate(s.add(start), end as usize - start) }
    }
});
expression!(get_env_len, reovim_get_env_len, (e, arg: *mut *const u8) -> i32, {
    // SAFETY: ID chartab is sampled once; pointer advances only when a name was found.
    unsafe {
        let table = crate::value::expression::evaluator::retired::hosts::reovim_chartab(); let start = *arg; let mut p = start;
        while *p != 0 && *table.add(*p as usize) & 0x20 != 0 { p = p.add(1); }
        let len = p.offset_from(start) as i32; if len != 0 { *arg = p; } len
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
    // SAFETY: the literal key is copied before the input cursor advances.
    unsafe {
        let start = *arg;
        let bytes = core::ffi::CStr::from_ptr(start.cast()).to_bytes();
        let Some((key_len, next_off)) = scan_literal_key_bytes(bytes) else {
            return 0;
        };
        (*tv).kind = STRING;
        (*tv).data.string = duplicate(start, key_len);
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
expression!(eval_addblob, reovim_eval_addblob, (e, a: *mut Value, b: *mut Value) -> (), {
    // SAFETY: allocate disjoint result before releasing the old first operand, including self-aliasing inputs.
    unsafe {
        let one = (*a).data.blob;
        let two = (*b).data.blob;
        let dest = blob_alloc();
        let n1 = i64::from(blob_len(one));
        let n2 = i64::from(blob_len(two));
        let n = n1 + n2;
        if (0..=i64::from(i32::MAX)).contains(&n) {
            garray::grow(ptr::addr_of_mut!((*dest).array), n as i32);
            let dst = core::slice::from_raw_parts_mut((*dest).array.data, n as usize);
            if n1 > 0 {
                let s1 = core::slice::from_raw_parts((*one).array.data, n1 as usize);
                dst[..n1 as usize].copy_from_slice(s1);
            }
            if n2 > 0 {
                let s2 = core::slice::from_raw_parts((*two).array.data, n2 as usize);
                dst[n1 as usize..].copy_from_slice(s2);
            }
            (*dest).array.len = n as i32;
        }
        clear_value(a);
        blob_set_ret(a, dest);
    }
});
expression!(eval_addlist, reovim_eval_addlist, (e, a: *mut Value, b: *mut Value) -> i32, {
    // SAFETY: temporary is initialized by concatenation before replacing the first operand.
    unsafe {
        let mut temp = empty_value();
        if list_concat((*a).data.list, (*b).data.list, &mut temp) == 0 {
            clear_value(a);
            clear_value(b);
            return 0;
        }
        clear_value(a);
        ptr::write(a, temp);
        1
    }
});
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
expression!(eval_concat_str, reovim_eval_concat_str, (e, a: *mut Value, b: *mut Value) -> i32, {
    // SAFETY: separate number buffers survive until the new string is allocated; cleanup follows C order.
    unsafe {
        let mut one = [0u8; 65];
        let mut two = [0u8; 65];
        let s1 = value_string(a, one.as_mut_ptr());
        let s1 = if s1.is_null() {
            crate::value::host::empty()
        } else {
            s1
        };
        let s2 = value_string(b, two.as_mut_ptr());
        if s2.is_null() {
            clear_value(a);
            clear_value(b);
            return 0;
        }
        if grow_string_tv(e, a, s2) == 1 {
            return 1;
        }
        let b1 = core::ffi::CStr::from_ptr(s1.cast()).to_bytes();
        let b2 = core::ffi::CStr::from_ptr(s2.cast()).to_bytes();
        let total = b1.len().wrapping_add(b2.len());
        let dest = crate::allocation::xmalloc(total.wrapping_add(1)).cast::<u8>();
        let dst = core::slice::from_raw_parts_mut(dest, total + 1);
        dst[..b1.len()].copy_from_slice(b1);
        dst[b1.len()..total].copy_from_slice(b2);
        dst[total] = 0;
        clear_value(a);
        (*a).kind = STRING;
        (*a).data.string = dest;
        1
    }
});
#[inline]
fn trim_trailing_newline_len(bytes: &[u8], keep: bool) -> usize {
    if !keep && bytes.last() == Some(&b'\n') {
        bytes.len() - 1
    } else {
        bytes.len()
    }
}
expression!(string_to_list, reovim_string_to_list, (e, s: *const u8, len: usize, keep: bool) -> *mut List, {
    // SAFETY: caller supplies a readable slice of `len` bytes.
    unsafe {
        let trimmed = if len == 0 {
            0
        } else {
            trim_trailing_newline_len(core::slice::from_raw_parts(s, len), keep)
        };
        let list = list_alloc(-1);
        crate::value::expression::evaluator::retired::hosts::encode_list_write(list.cast(), s, trimmed);
        list
    }
});
use crate::ffi::libc_ext::{atan2, fmod, pow, strtod};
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
expression!(float_op_wrapper, reovim_float_op_wrapper, (e, args: *mut Value, ret: *mut Value, op: unsafe extern "C" fn(f64) -> f64) -> (), {
    // SAFETY: caller supplies a live function pointer; failed conversion retains the C zero result.
    unsafe { let mut f = 0.0; (*ret).kind = FLOAT; (*ret).data.float = if crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args, &mut f) { op(f) } else { 0.0 }; }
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
expression!(f_abs, reovim_f_abs, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: only active union members are read; integer negation preserves native wrapping bits.
    unsafe {
        if (*args).kind == FLOAT { (*ret).kind = FLOAT; (*ret).data.float = (*args).data.float.abs(); }
        else { let mut error = false; let n = value_number(args, &mut error); (*ret).data.number = vim_abs_i64(n, error); }
    }
});
expression!(f_and, reovim_f_and, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: both conversions keep the original diagnostic order and NULL error behavior.
    unsafe { (*ret).data.number = value_number(args, ptr::null_mut()) & value_number(args.add(1), ptr::null_mut()); }
});
expression!(f_or, reovim_f_or, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: original sequential conversions precede the bitwise operation.
    unsafe { (*ret).data.number = value_number(args, ptr::null_mut()) | value_number(args.add(1), ptr::null_mut()); }
});
expression!(f_xor, reovim_f_xor, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: original sequential conversions precede the bitwise operation.
    unsafe { (*ret).data.number = value_number(args, ptr::null_mut()) ^ value_number(args.add(1), ptr::null_mut()); }
});
expression!(f_invert, reovim_f_invert, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: number conversion shares the existing borrowed host diagnostics.
    unsafe { (*ret).data.number = !value_number(args, ptr::null_mut()); }
});
expression!(f_atan2, reovim_f_atan2, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: preserve short-circuit argument conversion and the platform math library.
    unsafe { let(mut a,mut b)=(0.0,0.0); (*ret).kind=FLOAT; (*ret).data.float=if crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args,&mut a) && crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args.add(1),&mut b) { atan2(a,b) } else { 0.0 }; }
});
expression!(f_fmod, reovim_f_fmod, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: both arguments are checked before the original platform remainder operation.
    unsafe { let(mut a,mut b)=(0.0,0.0); (*ret).kind=FLOAT; (*ret).data.float=if crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args,&mut a) && crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args.add(1),&mut b) { fmod(a,b) } else { 0.0 }; }
});
expression!(f_pow, reovim_f_pow, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: both arguments are checked before the original platform exponent operation.
    unsafe { let(mut a,mut b)=(0.0,0.0); (*ret).kind=FLOAT; (*ret).data.float=if crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args,&mut a) && crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args.add(1),&mut b) { pow(a,b) } else { 0.0 }; }
});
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
expression!(f_float2nr, reovim_f_float2nr, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: original limit checks precede conversion; NaN has no defined C integer-cast result.
    unsafe {
        let mut f = 0.0;
        if !crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(args, &mut f) {
            return;
        }
        (*ret).data.number = vim_float2nr(f);
    }
});
expression!(f_isinf, reovim_f_isinf, (_e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: leave the preinitialized result untouched when the argument is not infinite.
    unsafe { if (*args).kind == FLOAT && (*args).data.float.is_infinite() { (*ret).data.number=if (*args).data.float > 0.0 { 1 } else { -1 }; } }
});
expression!(f_isnan, reovim_f_isnan, (_e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: short-circuit tag check precedes the active float read.
    unsafe { (*ret).data.number=i64::from((*args).kind == FLOAT && (*args).data.float.is_nan()); }
});
expression!(f_empty, reovim_f_empty, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: active nullable containers use the same empty/null and partial rules as C.
    unsafe {
        let empty = match (*args).kind {
            STRING | FUNC => (*args).data.string.is_null() || *(*args).data.string == 0,
            PARTIAL => false, NUMBER => (*args).data.number == 0, FLOAT => (*args).data.float == 0.0,
            LIST => list_len((*args).data.list)==0,
            DICT => (*args).data.dict.is_null() || (*(*args).data.dict).table.used==0,
            BOOL => (*args).data.small != 1, SPECIAL => (*args).data.small == 0,
            BLOB => blob_len((*args).data.blob)==0,
            UNKNOWN => { crate::value::expression::evaluator::retired::hosts::internal_error(c"f_empty(UNKNOWN)".as_ptr().cast()); true },
            _ => unreachable!(),
        }; (*ret).data.number=i64::from(empty);
    }
});
expression!(f_len, reovim_f_len, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: scalar stringify uses a local number buffer; container metadata is only borrowed.
    unsafe {
        (*ret).data.number = match (*args).kind {
            NUMBER | STRING => { let mut buf=[0u8;65]; let s=value_string(args,buf.as_mut_ptr()); garray::string_len(if s.is_null() { crate::value::host::empty() } else { s }) as i64 },
            LIST => i64::from(list_len((*args).data.list)),
            BLOB => i64::from(blob_len((*args).data.blob)),
            DICT => if (*args).data.dict.is_null() { 0 } else { (*(*args).data.dict).table.used as i64 },
            _ => { (crate::value::typval_retired::reovim_value_message)(c"E701: Invalid type for len()".as_ptr().cast()); return; },
        };
    }
});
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
expression!(f_type, reovim_f_type, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: values retain the pinned VAR_TYPE_* mapping, including BLOB's noncontiguous value.
    unsafe {
        (*ret).data.number = match vim_type_code((*args).kind) {
            Some(code) => code,
            None => {
                crate::value::expression::evaluator::retired::hosts::internal_error(
                    c"f_type(UNKNOWN)".as_ptr().cast(),
                );
                -1
            }
        };
    }
});
expression!(f_nr2char, reovim_f_nr2char, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: validation precedes legacy UTF byte encoding into a sufficiently large stack buffer.
    unsafe {
        if (*args.add(1)).kind != UNKNOWN && !tv_check_num(e,args.add(1)) { return; }
        let mut error=false; let n=value_number(args,&mut error); if error { return; }
        if n<0 { (crate::value::typval_retired::reovim_value_message)(c"E5070: Character number must not be less than zero".as_ptr().cast()); return; }
        if n>i64::from(i32::MAX) { crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(c"E5071: Character number must not be greater than INT_MAX (%i)".as_ptr().cast(),i32::MAX); return; }
        let mut buf=[0u8;7]; let len=crate::unicode::reovim_utf_char2bytes(n as i32,buf.as_mut_ptr()) as usize;
        (*ret).kind=STRING; (*ret).data.string=duplicate(buf.as_ptr(),len);
    }
});
expression!(f_deepcopy, reovim_f_deepcopy, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: optional boolean validation occurs before copy-ID generation and recursive copying.
    unsafe {
        if tv_check_for_opt_bool_arg(e,args,1)==0 { return; }
        let n=if (*args.add(1)).kind==UNKNOWN { 0 } else { value_number(args.add(1),ptr::null_mut()) };
        let id=if n==0 { crate::value::expression::evaluator::retired::get_copyID() } else { 0 };
        crate::value::host::deep_copy(ptr::null(),args,ret,true,id);
    }
});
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

expression!(f_range, reovim_f_range, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: produce host-owned nodes with the original argument/error order and wrapping native arithmetic.
    unsafe {
        let mut error = false;
        let mut start = value_number(args, &mut error);
        let end;
        let mut stride = 1;
        if (*args.add(1)).kind == UNKNOWN {
            end = start.wrapping_sub(1);
            start = 0;
        } else {
            end = value_number(args.add(1), &mut error);
            if (*args.add(2)).kind != UNKNOWN {
                stride = value_number(args.add(2), &mut error);
            }
        }
        if error {
            return;
        }
        let plan = match plan_vim_range(start, end, stride) {
            Ok(plan) => plan,
            Err(RangeError::ZeroStride) => {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E726: Stride is zero".as_ptr().cast(),
                );
                return;
            }
            Err(RangeError::StartPastEnd) => {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E727: Start past end".as_ptr().cast(),
                );
                return;
            }
        };
        list_alloc_ret(ret, plan.capacity);
        let mut i = plan.start;
        while if plan.stride > 0 {
            i <= plan.end
        } else {
            i >= plan.end
        } {
            list_append_number((*ret).data.list, i);
            i = i.wrapping_add(plan.stride);
        }
    }
});
expression!(non_zero_arg, reovim_non_zero_arg, (_e, args: *mut Value) -> bool, {
    // SAFETY: only the active scalar member is read; other types are deliberately false.
    unsafe { match (*args).kind { NUMBER=>(*args).data.number!=0,BOOL=>(*args).data.small==1,STRING=>!(*args).data.string.is_null() && *(*args).data.string!=0,_=>false } }
});
/// Pure Safe Rust `splitmix32` PRNG step matching Vim's `srand()` seeding step.
#[inline]
pub fn splitmix32_step(state: &mut u32) -> u32 {
    *state = state.wrapping_add(0x9e37_79b9);
    let mut z = *state;
    z = (z ^ (z >> 16)).wrapping_mul(0x85eb_ca6b);
    z = (z ^ (z >> 13)).wrapping_mul(0xc2b2_ae35);
    z ^ (z >> 16)
}
expression!(splitmix32, reovim_splitmix32, (_e, x: *mut u32) -> u32, {
    // SAFETY: Caller supplies an exclusive, aligned, live `u32` seed pointer.
    unsafe { splitmix32_step(&mut *x) }
});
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
expression!(shuffle_xoshiro128starstar, reovim_shuffle_xoshiro128starstar, (_e, x: *mut u32, y: *mut u32, z: *mut u32, w: *mut u32) -> u32, {
    // SAFETY: preserve sequential raw writes even for aliasing seed pointers; rotate/wrapping operations match unsigned C.
    unsafe {
        let result=(*y).wrapping_mul(5).rotate_left(7).wrapping_mul(9); let t=*y<<9;
        *z^=*x; *w^=*y; *y^=*z; *x^=*w; *z^=t; *w=(*w).rotate_left(11); result
    }
});
expression!(f_srand, reovim_f_srand, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: return list is allocated before seed conversion as in C, including error exits.
    unsafe {
        let l=list_alloc_ret(ret,4); let mut seed=0;
        if (*args).kind==UNKNOWN { crate::value::expression::evaluator::retired::hosts::reovim_expression_seed(&mut seed); }
        else { let mut error=false; seed=value_number(args,&mut error) as u32; if error { return; } }
        for _ in 0..4 { let n=splitmix32(e,&mut seed); list_append_number(l,i64::from(n)); }
    }
});
pub(crate) fn flatten_common(
    e: &ExpressionFrame,
    args: &mut [Value],
    ret: &mut Value,
    make_copy: bool,
) {
    // SAFETY: validate depth and lock before modifying nodes; preserve copy/reference ownership transitions.
    unsafe {
        if args[0].kind != LIST {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E686: Argument of %s must be a List".as_ptr().cast(),
                c"flatten()".as_ptr().cast(),
            );
            return;
        }
        let mut error = false;
        let depth = match args.get(1) {
            Some(arg1) => value_number(arg1, &mut error) as i32,
            None => 999999,
        };
        if error {
            return;
        }
        if depth < 0 {
            (crate::value::typval_retired::reovim_value_message)(
                c"E900: maxdepth must be non-negative number"
                    .as_ptr()
                    .cast(),
            );
            return;
        }
        let mut l = args[0].data.list;
        ret.kind = LIST;
        ret.data.list = l;
        if l.is_null() {
            return;
        }
        if make_copy {
            l = list_copy(
                ptr::null(),
                l,
                false,
                crate::value::expression::evaluator::retired::get_copyID(),
            );
            ret.data.list = l;
            if l.is_null() {
                return;
            }
        } else {
            if value_check_lock(
                e,
                (*l).lock,
                c"flatten() argument".as_ptr().cast(),
                crate::value::TV_TRANSLATE,
            ) {
                return;
            }
            (*l).refs += 1;
        }
        list_flatten(l, ptr::null_mut(), i64::from((*l).len), i64::from(depth));
    }
}
expression!(count_list, reovim_count_list, (e, l: *mut List, needle: *mut Value, index: i64, ic: bool) -> i64, {
    // SAFETY: linked nodes stay live for equality; normalized lookup preserves the original cached index.
    unsafe {
        if list_len(l)==0 { return 0; }
        let mut item=list_find(l,index as i32);
        if item.is_null() { (crate::value::typval_retired::reovim_value_number_error)(crate::value::host::list_index_error(),index); return 0; }
        let mut n=0;
        while !item.is_null() { if value_equal(ptr::addr_of_mut!((*item).value),needle,ic) { n+=1; } item=(*item).next; }
        n
    }
});
expression!(count_dict, reovim_count_dict, (e, d: *mut Dict, needle: *mut Value, ic: bool) -> i64, {
    // SAFETY: traverse the original occupied hash slots, borrowing each live dictionary value.
    unsafe {
        if d.is_null() { return 0; } let mut n=0;
        each_dict(d,|_,item| { if value_equal(ptr::addr_of_mut!((*item).value),needle,ic) { n+=1; } true }); n
    }
});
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

expression!(count_string, reovim_count_string, (e, haystack: *const u8, needle: *const u8, ic: bool) -> i64, {
    // SAFETY: matches skip the full needle, while failures advance one character with its composing characters, like MB_PTR_ADV.
    unsafe {
        if haystack.is_null() || needle.is_null() || *needle == 0 {
            return 0;
        }
        if !ic {
            let h = core::ffi::CStr::from_ptr(haystack.cast()).to_bytes();
            let n = core::ffi::CStr::from_ptr(needle.cast()).to_bytes();
            return count_nonoverlapping_bytes(h, n);
        }
        let len = garray::string_len(needle);
        let mut p = haystack;
        let mut n = 0;
        while *p != 0 {
            if crate::value::expression::evaluator::retired::hosts::mb_strnicmp(p, needle, len) == 0
            {
                n += 1;
                p = p.add(len);
            } else {
                p = p.add(cluster(e, p));
            }
        }
        n
    }
});
expression!(f_count, reovim_f_count, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: optional conversions preserve error short-circuiting and dictionary's fourth-argument rule.
    unsafe {
        let mut error=false; let mut n=0; let ic=if (*args.add(2)).kind!=UNKNOWN { value_number(args.add(2),&mut error) as i32 } else { 0 };
        if !error { match (*args).kind {
            STRING => { let mut buf=[0u8;65]; n=count_string(e,(*args).data.string,value_string(args.add(1),buf.as_mut_ptr()),ic!=0); },
            LIST => { let index=if (*args.add(2)).kind!=UNKNOWN && (*args.add(3)).kind!=UNKNOWN { value_number(args.add(3),&mut error) } else { 0 }; if !error { n=count_list(e,(*args).data.list,args.add(1),index,ic!=0); } },
            DICT => { let d=(*args).data.dict; if !d.is_null() { if (*args.add(2)).kind!=UNKNOWN && (*args.add(3)).kind!=UNKNOWN { (crate::value::typval_retired::reovim_value_message)(c"E474: Invalid argument".as_ptr().cast()); } else { n=count_dict(e,d,args.add(1),ic!=0); } } },
            _ => (crate::value::typval_retired::reovim_value_string_error)(c"E706: Argument of %s must be a List, String or Dictionary".as_ptr().cast(),c"count()".as_ptr().cast()),
        } }
        (*ret).data.number=n;
    }
});
pub(crate) fn max_min(_e: &ExpressionFrame, tv: &Value, ret: &mut Value, maximum: bool) {
    // SAFETY: leave zero on empty/error exits; preserve original numeric conversion order over live nodes/slots.
    unsafe {
        ret.data.number = 0;
        let mut n = if maximum { i64::MIN } else { i64::MAX };
        let mut error = false;
        let mut visit = |value: *const Value| {
            let i = value_number(value, &mut error);
            if !error && if maximum { i > n } else { i < n } {
                n = i;
            }
            !error
        };
        match tv.kind {
            LIST => {
                let l = tv.data.list;
                if list_len(l) == 0 {
                    return;
                }
                let mut item = first(l);
                while !item.is_null() {
                    if !visit(ptr::addr_of!((*item).value)) {
                        return;
                    }
                    item = (*item).next;
                }
            }
            DICT => {
                let d = tv.data.dict;
                if d.is_null() || (*d).table.used == 0 {
                    return;
                }
                each_dict(d, |_, di| visit(ptr::addr_of!((*di).value)));
                if error {
                    return;
                }
            }
            _ => {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E712: Argument of %s must be a List or Dictionary"
                        .as_ptr()
                        .cast(),
                    if maximum { c"max()" } else { c"min()" }.as_ptr().cast(),
                );
                return;
            }
        }
        ret.data.number = n;
    }
}
#[inline]
fn dict2list_entries<const WHAT: i32>(d: &mut Dict, l: &mut List) {
    // SAFETY: preserve dictionary slot traversal and each mode's Native allocation/refcount order.
    unsafe {
        each_dict(d, |_, di| {
            let key = ptr::addr_of!((*di).key).cast::<u8>();
            match WHAT {
                0 => list_append_string(l, key, -1),
                1 => list_append_tv(l, ptr::addr_of!((*di).value)),
                2 => {
                    let inner = list_alloc(2);
                    list_append_list(l, inner);
                    list_append_string(inner, key, -1);
                    list_append_tv(inner, ptr::addr_of!((*di).value));
                }
                _ => unreachable!(),
            }
            true
        });
    }
}
expression!(tv_dict2list, reovim_tv_dict2list, (e, args: *mut Value, ret: *mut Value, what: i32) -> (), {
    // SAFETY: key strings and copied values transfer ownership to new unlinked nodes before insertion.
    unsafe {
        if tv_check_for_dict_arg(e,args,0)==0 { list_alloc_ret(ret,0); return; }
        let d=(*args).data.dict; let l=list_alloc_ret(ret,if d.is_null() { 0 } else { (*d).table.used as isize }); if d.is_null() { return; }
        let (d, l) = (&mut *d, &mut *l);
        match what {
            0 => dict2list_entries::<0>(d, l),
            1 => dict2list_entries::<1>(d, l),
            2 => dict2list_entries::<2>(d, l),
            _ => dict2list_entries::<-1>(d, l),
        }
    }
});
expression!(tv_list2items, reovim_tv_list2items, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: append distinct child lists with each original value copied once.
    unsafe {
        let source=(*args).data.list; let l=list_alloc_ret(ret,list_len(source) as isize); let mut item=first(source); let mut index=0;
        while !item.is_null() { let pair=list_alloc(2); list_append_list(l,pair); list_append_number(pair,index); list_append_tv(pair,ptr::addr_of!((*item).value)); index+=1; item=(*item).next; }
    }
});
expression!(tv_blob2items, reovim_tv_blob2items, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: empty/null blobs avoid any buffer access; each byte/index pair owns its child list.
    unsafe {
        let blob = (*args).data.blob;
        let blen = blob_len(blob) as usize;
        let l = list_alloc_ret(ret, blen as isize);
        if blen == 0 {
            return;
        }
        let bytes = core::slice::from_raw_parts((*blob).array.data, blen);
        for (i, &byte) in bytes.iter().enumerate() {
            let pair = list_alloc(2);
            list_append_list(l, pair);
            list_append_number(pair, i as i64);
            list_append_number(pair, i64::from(byte));
        }
    }
});
expression!(tv_string2items, reovim_tv_string2items, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: each terminated cluster is borrowed until its owned child string is copied.
    unsafe {
        let mut p=(*args).data.string; let l=list_alloc_ret(ret,-1); if p.is_null() { return; } let mut index=0;
        while *p!=0 { let len=cluster(e,p); if len==0 { break; } let pair=list_alloc(2); list_append_list(l,pair); list_append_number(pair,index); list_append_string(pair,p,len as isize); index+=1; p=p.add(len); }
    }
});
expression!(f_has_key, reovim_f_has_key, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: type and NULL checks precede dictionary lookup; numeric keys share the original conversion.
    unsafe {
        if tv_check_for_dict_arg(e,args,0)==0 || (*args).data.dict.is_null() { return; }
        let mut buf=[0u8;65]; let key=value_string(args.add(1),buf.as_mut_ptr());
        (*ret).data.number=i64::from(!dict_find((*args).data.dict,if key.is_null() { crate::value::host::empty() } else { key },-1).is_null());
    }
});
expression!(f_items, reovim_f_items, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: type dispatch borrows only the selected source and allocates the corresponding items list.
    unsafe { match (*args).kind { STRING=>tv_string2items(e,args,ret),LIST=>tv_list2items(e,args,ret),BLOB=>tv_blob2items(e,args,ret),DICT=>tv_dict2list(e,args,ret,2),
        _=>crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(c"E1225: List, Dictionary, Blob or String required for argument %d".as_ptr().cast(),1) } }
});
expression!(f_list2str, reovim_f_list2str, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: conversions retain non-NULL error semantics and legacy 1..6-byte encoding, including embedded NUL.
    unsafe {
        (*ret).kind = STRING;
        (*ret).data.string = ptr::null_mut();
        if (*args).kind != LIST {
            (crate::value::typval_retired::reovim_value_message)(
                c"E474: Invalid argument".as_ptr().cast(),
            );
            return;
        }
        let l = (*args).data.list;
        if l.is_null() {
            return;
        }
        let mut array = empty_byte_garray(80);
        let mut item = first(l);
        while !item.is_null() {
            let mut error = false;
            let n = value_number(ptr::addr_of!((*item).value), &mut error) as i32;
            if (0..128).contains(&n) {
                garray::reovim_ga_append(&mut array, n as u8);
            } else {
                let mut buf = [0u8; 7];
                let len = crate::unicode::reovim_utf_char2bytes(n, buf.as_mut_ptr()) as usize;
                garray::concat(&mut array, buf.as_ptr(), len);
            }
            item = (*item).next;
        }
        garray::reovim_ga_append(&mut array, 0);
        (*ret).data.string = array.data;
    }
});
expression!(f_index, reovim_f_index, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: normalize offsets before raw container access and preserve optional-argument diagnostic ordering.
    unsafe {
        (*ret).data.number = -1;
        let mut idx = 0i32;
        let mut ic = false;
        if (*args).kind == BLOB {
            let mut error = false;
            let start_raw = if (*args.add(2)).kind != UNKNOWN {
                i64::from(value_number(args.add(2), &mut error) as i32)
            } else {
                0
            };
            if error {
                return;
            }
            let b = (*args).data.blob;
            if b.is_null() {
                return;
            }
            let blen = blob_len(b);
            let start = resolve_blob_start_index(blen, start_raw) as usize;
            if start >= blen as usize {
                return;
            }
            let bytes = core::slice::from_raw_parts((*b).array.data, blen as usize);
            for (i, &byte) in bytes.iter().enumerate().skip(start) {
                let mut tv = Value {
                    kind: NUMBER,
                    lock: 0,
                    data: Payload {
                        number: i64::from(byte),
                    },
                };
                if value_equal(&mut tv, args.add(1), false) {
                    (*ret).data.number = i as i64;
                    return;
                }
            }
            return;
        }
        if (*args).kind != LIST {
            (crate::value::typval_retired::reovim_value_message)(
                c"E897: List or Blob required".as_ptr().cast(),
            );
            return;
        }
        let l = (*args).data.list;
        if l.is_null() {
            return;
        }
        let mut item = first(l);
        if (*args.add(2)).kind != UNKNOWN {
            let mut error = false;
            let raw_idx = value_number(args.add(2), &mut error) as i32;
            let resolved = resolve_list_start_index(list_len(l), raw_idx);
            idx = resolved.unwrap_or(-1);
            item = if error {
                ptr::null_mut()
            } else if let Some(valid) = resolved {
                list_find(l, valid)
            } else {
                ptr::null_mut()
            };
            if (*args.add(3)).kind != UNKNOWN {
                ic = value_number(args.add(3), &mut error) != 0;
                if error {
                    item = ptr::null_mut();
                }
            }
        }
        while !item.is_null() {
            if value_equal(ptr::addr_of_mut!((*item).value), args.add(1), ic) {
                (*ret).data.number = i64::from(idx);
                break;
            }
            item = (*item).next;
            idx = idx.wrapping_add(1);
        }
    }
});
expression!(f_repeat, reovim_f_repeat, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: repeat count conversions and exact byte/metadata capacities follow the original branches.
    unsafe {
        let mut error = false;
        let n = value_number(args.add(1), &mut error);
        match (*args).kind {
            LIST => {
                let l = list_alloc_ret(
                    ret,
                    if n > 0 {
                        n.wrapping_mul(i64::from(list_len((*args).data.list))) as isize
                    } else {
                        0
                    },
                );
                for _ in 0..n.max(0) {
                    list_extend(l, (*args).data.list, ptr::null_mut());
                }
            }
            BLOB => {
                let dest = blob_alloc_ret(ret);
                let source = (*args).data.blob;
                if source.is_null() || n <= 0 {
                    return;
                }
                let slen = (*source).array.len;
                let len = i64::from(slen).wrapping_mul(n) as i32;
                if len <= 0 {
                    return;
                }
                garray::grow(ptr::addr_of_mut!((*dest).array), len);
                (*dest).array.len = len;
                let src_slice = core::slice::from_raw_parts((*source).array.data, slen as usize);
                if src_slice.iter().all(|&b| b == 0) {
                    return;
                }
                for i in 0..n {
                    blob_set_range(
                        dest,
                        i64::from((i as i32).wrapping_mul(slen)),
                        i64::from((i as i32).wrapping_add(1).wrapping_mul(slen).wrapping_sub(1)),
                        args,
                    );
                }
            }
            _ => {
                (*ret).kind = STRING;
                (*ret).data.string = ptr::null_mut();
                if n <= 0 {
                    return;
                }
                let mut buf = [0u8; 65];
                let s = value_string(args, buf.as_mut_ptr());
                let s = if s.is_null() {
                    crate::value::host::empty()
                } else {
                    s
                };
                let src_bytes = core::ffi::CStr::from_ptr(s.cast()).to_bytes();
                if src_bytes.is_empty() {
                    return;
                }
                let count = n as usize;
                let Some(len) = src_bytes.len().checked_mul(count) else {
                    return;
                };
                let dest = crate::allocation::xmalloc(len.wrapping_add(1)).cast::<u8>();
                let dst_slice = core::slice::from_raw_parts_mut(dest, len + 1);
                fill_repeated_bytes(src_bytes, count, &mut dst_slice[..len]);
                dst_slice[len] = 0;
                (*ret).data.string = dest;
            }
        }
    }
});
expression!(tv_list_remove, reovim_tv_list_remove, (e, args: *mut Value, ret: *mut Value, message: *const u8) -> (), {
    // SAFETY: returned item/range transfers existing node ownership; it is not copied or prematurely cleared.
    unsafe {
        let l=(*args).data.list; if value_check_lock(e,if l.is_null() { 2 } else { (*l).lock },message,crate::value::TV_TRANSLATE) { return; }
        let mut error=false; let idx=value_number(args.add(1),&mut error); if error { return; }
        let item=list_find(l,idx as i32); if item.is_null() { (crate::value::typval_retired::reovim_value_number_error)(crate::value::host::list_index_error(),idx); return; }
        if (*args.add(2)).kind==UNKNOWN { list_drop(l,item,item); ptr::copy_nonoverlapping(ptr::addr_of!((*item).value),ret,1); crate::allocation::xfree(item.cast()); return; }
        let end=value_number(args.add(2),&mut error); if error { return; }
        let last=list_find(l,end as i32); if last.is_null() { (crate::value::typval_retired::reovim_value_number_error)(crate::value::host::list_index_error(),end); return; }
        let mut count=0; let mut current=item;
        while !current.is_null() { count+=1; if current==last { break; } current=(*current).next; }
        if current.is_null() { (crate::value::typval_retired::reovim_value_message)(c"E16: Invalid range".as_ptr().cast()); }
        else { let target=list_alloc_ret(ret,count as isize); list_move(l,item,last,target,count); }
    }
});
expression!(extend_list, reovim_extend_list, (e, args: *mut Value, message: *const u8, is_new: bool, ret: *mut Value) -> (), {
    // SAFETY: new-copy failure/error cleanup and original-list locking occur before any insertion.
    unsafe {
        let mut one=(*args).data.list; let two=(*args.add(1)).data.list;
        if !is_new && value_check_lock(e,if one.is_null() { 2 } else { (*one).lock },message,crate::value::TV_TRANSLATE) { return; }
        if is_new { one=list_copy(ptr::null(),one,false,crate::value::expression::evaluator::retired::get_copyID()); if one.is_null() { return; } }
        let mut item=ptr::null_mut(); let mut error=false;
        if (*args.add(2)).kind!=UNKNOWN {
            let before=value_number(args.add(2),&mut error) as i32;
            if !error && before!=list_len(one) { item=list_find(one,before); if item.is_null() { (crate::value::typval_retired::reovim_value_number_error)(crate::value::host::list_index_error(),i64::from(before)); error=true; } }
        }
        if error { if is_new { list_unref(one); } return; }
        list_extend(one,two,item);
        if is_new { ptr::write(ret,Value{kind:LIST,lock:0,data:Payload{list:one}}); }
        else { copy_temporary(&*args,&mut *ret); }
    }
});
expression!(extend_dict, reovim_extend_dict, (e, args: *mut Value, message: *const u8, is_new: bool, ret: *mut Value) -> (), {
    // SAFETY: action buffer stays live through extension and error reporting; copies own their initial reference.
    unsafe {
        let mut one=(*args).data.dict; let two=(*args.add(1)).data.dict;
        if one.is_null() { assert!(value_check_lock(e,2,message,crate::value::TV_TRANSLATE)); return; }
        if two.is_null() { copy_temporary(&*args,&mut *ret); return; }
        if !is_new && value_check_lock(e,(*one).lock,message,crate::value::TV_TRANSLATE) { return; }
        if is_new { one=dict_copy(ptr::null(),one,false,crate::value::expression::evaluator::retired::get_copyID()); if one.is_null() { return; } }
        let mut buf=[0u8;65]; let mut action=c"force".as_ptr().cast::<u8>();
        if (*args.add(2)).kind!=UNKNOWN {
            action=value_string(args.add(2),buf.as_mut_ptr()); if action.is_null() { if is_new { dict_unref(one); } return; }
            let bytes=std::ffi::CStr::from_ptr(action.cast()).to_bytes();
            if !is_valid_dict_extend_action(bytes) {
                if is_new {
                    dict_unref(one);
                }
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E475: Invalid argument: %s".as_ptr().cast(),
                    action,
                );
                return;
            }
        }
        dict_extend(one,two,action);
        if is_new { ptr::write(ret,Value{kind:DICT,lock:0,data:Payload{dict:one}}); } else { copy_temporary(&*args,&mut *ret); }
    }
});
expression!(extend, reovim_extend, (e, args: *mut Value, ret: *mut Value, message: *mut u8, is_new: bool) -> (), {
    // SAFETY: dispatch only matching source/destination types, preserving the original diagnostic.
    unsafe {
        if (*args).kind==LIST && (*args.add(1)).kind==LIST { extend_list(e,args,message,is_new,ret); }
        else if (*args).kind==DICT && (*args.add(1)).kind==DICT { extend_dict(e,args,message,is_new,ret); }
        else { (crate::value::typval_retired::reovim_value_string_error)(c"E712: Argument of %s must be a List or Dictionary".as_ptr().cast(),if is_new { c"extendnew()" } else { c"extend()" }.as_ptr().cast()); }
    }
});
expression!(f_add, reovim_f_add, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: original default failure value, NULL container checks and lock-before-mutation ordering are retained.
    unsafe {
        (*ret).data.number=1; let message=c"add() argument".as_ptr().cast();
        match (*args).kind {
            LIST=>{ let l=(*args).data.list; if !value_check_lock(e,if l.is_null() {2}else{(*l).lock},message,crate::value::TV_TRANSLATE) { list_append_tv(l,args.add(1)); copy_temporary(&*args,&mut *ret); } },
            BLOB=>{ let b=(*args).data.blob; if !b.is_null() && !value_check_lock(e,(*b).lock,message,crate::value::TV_TRANSLATE) { let mut error=false; let n=value_number(args.add(1),&mut error); if !error { garray::reovim_ga_append(ptr::addr_of_mut!((*b).array),n as u8); copy_temporary(&*args,&mut *ret); } } },
            _=>(crate::value::typval_retired::reovim_value_message)(c"E897: List or Blob required".as_ptr().cast()),
        }
    }
});
expression!(f_insert, reovim_f_insert, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: blob shifts use overlapping copy; list insertion validates its cached index before allocating.
    unsafe {
        let message=c"insert() argument".as_ptr().cast(); let mut error=false;
        if (*args).kind==BLOB {
            let b=(*args).data.blob; if b.is_null() || value_check_lock(e,(*b).lock,message,crate::value::TV_TRANSLATE) { return; }
            let len=blob_len(b); let mut before=0;
            if (*args.add(2)).kind!=UNKNOWN {
                before=value_number(args.add(2),&mut error) as i32; if error { return; }
                if before<0 || before>len { let mut buf=[0u8;65]; let s=value_string(args.add(2),buf.as_mut_ptr()); (crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),if s.is_null(){crate::value::host::empty()}else{s}); return; }
            }
            let n=value_number(args.add(1),&mut error) as i32; if error { return; }
            if !(0..=255).contains(&n) { let mut buf=[0u8;65]; let s=value_string(args.add(1),buf.as_mut_ptr()); (crate::value::typval_retired::reovim_value_string_error)(c"E475: Invalid argument: %s".as_ptr().cast(),if s.is_null(){crate::value::host::empty()}else{s}); return; }
            garray::grow(ptr::addr_of_mut!((*b).array), 1);
            let slice = core::slice::from_raw_parts_mut((*b).array.data, len as usize + 1);
            slice.copy_within(before as usize..len as usize, before as usize + 1);
            slice[before as usize] = n as u8;
            (*b).array.len += 1;
            copy_temporary(&*args, &mut *ret);
        } else if (*args).kind!=LIST { (crate::value::typval_retired::reovim_value_string_error)(c"E899: Argument of %s must be a List or Blob".as_ptr().cast(),c"insert()".as_ptr().cast()); }
        else {
            let l=(*args).data.list; if value_check_lock(e,if l.is_null(){2}else{(*l).lock},message,crate::value::TV_TRANSLATE) { return; }
            let before=if (*args.add(2)).kind==UNKNOWN {0}else{value_number(args.add(2),&mut error)}; if error { return; }
            let item=if before==i64::from(list_len(l)) { ptr::null_mut() } else { let p=list_find(l,before as i32); if p.is_null() { (crate::value::typval_retired::reovim_value_number_error)(crate::value::host::list_index_error(),before); return; } p };
            list_insert_tv(l,args.add(1),item); copy_temporary(&*args,&mut *ret);
        }
    }
});
expression!(f_reverse, reovim_f_reverse, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: type validation precedes pointer access; string reversal directly shares the Rust cluster implementation.
    unsafe {
        if tv_check_for_string_or_list_or_blob_arg(e,args,0)==0 { return; }
        match (*args).kind {
            BLOB => {
                let b = (*args).data.blob;
                let len = blob_len(b);
                if len > 1 {
                    core::slice::from_raw_parts_mut((*b).array.data, len as usize).reverse();
                }
                blob_set_ret(ret, b);
            }
            STRING=>{ (*ret).kind=STRING; (*ret).data.string=if (*args).data.string.is_null(){ptr::null_mut()}else{crate::text_unicode::reovim_text_reverse_clusters((*args).data.string,crate::value::expression::evaluator::retired::hosts::utf8proc_grapheme_break_stateful,*crate::startup::globals_retired::p_arshape.get().cast_const().cast::<i32>() != 0 && *crate::startup::globals_retired::p_tbidi.get().cast_const().cast::<i32>() == 0,crate::value::expression::evaluator::retired::hosts::xmalloc)}; },
            LIST=>{ let l=(*args).data.list; if !value_check_lock(e,if l.is_null(){2}else{(*l).lock},c"reverse() argument".as_ptr().cast(),crate::value::TV_TRANSLATE) { list_reverse(l); (*ret).kind=LIST; (*ret).data.list=l; if !l.is_null(){(*l).refs+=1;} } },
            _=>unreachable!(),
        }
    }
});
#[repr(C)]
pub struct Join {
    string: *mut u8,
    len: usize,
    tofree: *mut u8,
}
expression!(tv_callback_equal, reovim_tv_callback_equal, (_e, one: *const Callback, two: *const Callback) -> bool, {
    // SAFETY: callback kind selects only its initialized union member; partial/Lua comparisons preserve identity.
    unsafe {
        if (*one).kind != (*two).kind {
            return false;
        }
        match CallbackKind::from_raw((*one).kind) {
            Some(CallbackKind::None) => true,
            Some(CallbackKind::Func) => {
                std::ffi::CStr::from_ptr((*one).data.pointer.cast())
                    == std::ffi::CStr::from_ptr((*two).data.pointer.cast())
            }
            Some(CallbackKind::Partial) => (*one).data.pointer == (*two).data.pointer,
            Some(CallbackKind::Lua | CallbackKind::Script4 | CallbackKind::Script5) => {
                (*one).data.lua_ref == (*two).data.lua_ref
            }
            None => unreachable!(),
        }
    }
});
expression!(callback_free, reovim_callback_free, (e, cb: *mut Callback) -> (), {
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
expression!(callback_copy, reovim_callback_copy, (e, dest: *mut Callback, src: *mut Callback) -> (), {
    // SAFETY: read/write only the active union member, retaining partial/function/Lua reference ownership.
    unsafe {
        (*dest).kind = (*src).kind;
        match CallbackKind::from_raw((*src).kind) {
            Some(CallbackKind::Partial) => {
                let p = (*src).data.pointer;
                (*dest).data.pointer = p;
                (*p.cast::<Partial>()).refs += 1;
            }
            Some(CallbackKind::Func) => {
                let s = (*src).data.pointer.cast::<u8>();
                (*dest).data.pointer = duplicate(s, garray::string_len(s)).cast();
                (crate::value::typval_retired::reovim_value_func_ref)((*src).data.pointer.cast());
            }
            Some(CallbackKind::Lua) => {
                (*dest).data.lua_ref =
                    crate::value::expression::evaluator::retired::hosts::api_new_luaref(
                        (*src).data.lua_ref,
                    );
            }
            Some(CallbackKind::Script4 | CallbackKind::Script5) => {
                (*dest).data.lua_ref = crate::script::copy_ref(
                    crate::script::ScriptEngine::from_callback_kind((*src).kind)
                        .expect("script kind"),
                    (*src).data.lua_ref,
                );
            }
            _ => (*dest).data.pointer = ptr::null_mut(),
        }
    }
});
expression!(callback_put, reovim_callback_put, (e, cb: *mut Callback, tv: *mut Value) -> (), {
    // SAFETY: output lock is deliberately preserved; only the selected active payload is written.
    unsafe {
        match CallbackKind::from_raw((*cb).kind) {
            Some(CallbackKind::Partial) => {
                let p = (*cb).data.pointer;
                (*tv).kind = PARTIAL;
                (*tv).data.pointer = p;
                (*p.cast::<Partial>()).refs += 1;
            }
            Some(CallbackKind::Func) => {
                let s = (*cb).data.pointer.cast::<u8>();
                (*tv).kind = FUNC;
                (*tv).data.string = duplicate(s, garray::string_len(s));
                (crate::value::typval_retired::reovim_value_func_ref)(s);
            }
            _ => {
                (*tv).kind = SPECIAL;
                (*tv).data.small = 0;
            }
        }
    }
});
expression!(callback_to_string, reovim_callback_to_string, (e, cb: *mut Callback, arena: *mut c_void) -> *mut u8, {
    // SAFETY: the platform formatter retains truncation, byte strings and NULL partial-name handling.
    unsafe {
        if CallbackKind::from_raw((*cb).kind) == Some(CallbackKind::Lua) {
            return crate::value::expression::evaluator::retired::hosts::nlua_funcref_str(
                (*cb).data.lua_ref,
                arena,
            );
        }
        if let Some(engine) = crate::script::ScriptEngine::from_callback_kind((*cb).kind) {
            let label = engine.label((*cb).data.lua_ref);
            // Same ownership as `nlua_funcref_str`: in `arena` when given, else xmalloc'd.
            let out = crate::allocation::reovim_arena_alloc(arena.cast(), label.len() + 1, false)
                .cast::<u8>();
            let dst = core::slice::from_raw_parts_mut(out, label.len() + 1);
            dst[..label.len()].copy_from_slice(label.as_bytes());
            dst[label.len()] = 0;
            return out;
        }
        let msg = crate::allocation::xmalloc(101).cast::<u8>();
        *msg.add(100) = 0;
        match CallbackKind::from_raw((*cb).kind) {
            Some(CallbackKind::Func) => {
                crate::value::expression::evaluator::retired::hosts::reovim_expression_callback_format(
                    msg,
                    100,
                    c"<vim function: %s>".as_ptr().cast(),
                    (*cb).data.pointer.cast(),
                );
            }
            Some(CallbackKind::Partial) => {
                crate::value::expression::evaluator::retired::hosts::reovim_expression_callback_format(
                    msg,
                    100,
                    c"<vim partial: %s>".as_ptr().cast(),
                    (*(*cb).data.pointer.cast::<Partial>()).name,
                );
            }
            _ => *msg = 0,
        }
        msg
    }
});
expression!(tv_dict_watcher_add, reovim_tv_dict_watcher_add, (e, d: *mut Dict, pattern: *const u8, len: usize, cb: *const Callback) -> (), {
    // SAFETY: callback bytes transfer ownership to an allocated watcher linked at the existing queue tail.
    unsafe {
        if d.is_null() { return; } let w=crate::allocation::xmalloc(size_of::<DictWatcher>()).cast::<DictWatcher>();
        ptr::copy_nonoverlapping(cb,ptr::addr_of_mut!((*w).callback),1); (*w).pattern=duplicate(pattern,len); (*w).len=len; (*w).busy=false; (*w).needs_free=false;
        let head=ptr::addr_of_mut!((*d).watchers); let node=ptr::addr_of_mut!((*w).node); let tail=(*head).prev;
        (*node).prev=tail; (*node).next=head; (*tail).next=node; (*head).prev=node;
    }
});
expression!(tv_dict_watcher_free, reovim_tv_dict_watcher_free, (e, w: *mut DictWatcher) -> (), {
    // SAFETY: detached owned watcher releases callback, pattern, then its allocation exactly once.
    unsafe { callback_free(e,ptr::addr_of_mut!((*w).callback)); crate::allocation::xfree((*w).pattern.cast()); crate::allocation::xfree(w.cast()); }
});
expression!(tv_dict_watcher_matches, reovim_tv_dict_watcher_matches, (_e, w: *mut DictWatcher, key: *const u8) -> bool, {
    // SAFETY: `w.pattern` is valid for `w.len` bytes and `key` is a NUL-terminated C string.
    unsafe {
        let pattern = if (*w).len == 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*w).pattern, (*w).len)
        };
        let key_bytes = std::ffi::CStr::from_ptr(key.cast()).to_bytes();
        dict_watcher_pattern_matches(pattern, key_bytes)
    }
});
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
    // SAFETY: traversal tracks earlier busy watchers and defers freeing exactly when the original queue is busy.
    unsafe {
        if d.is_null() { return false; } let head=ptr::addr_of_mut!((*d).watchers); let mut node=(*head).next; let mut busy=false;
        while node!=head {
            let w=watcher(node); busy|=(*w).busy;
            if tv_callback_equal(e,ptr::addr_of!((*w).callback),cb) && (*w).len==len && core::slice::from_raw_parts((*w).pattern,len)==core::slice::from_raw_parts(pattern,len) {
                if busy { (*w).needs_free=true; } else { unlink(node); tv_dict_watcher_free(e,w); } return true;
            } node=(*node).next;
        } false
    }
});
expression!(tv_dict_watcher_notify, reovim_tv_dict_watcher_notify, (e, d: *mut Dict, key: *const u8, new_value: *mut Value, old_value: *mut Value) -> (), {
    // SAFETY: retain dictionary during callbacks; queue iteration saves next before callbacks and deferred frees.
    unsafe {
        let key_copy=duplicate(key,garray::string_len(key));
        let data=dict_alloc(); (*data).refs+=1;
        let mut args=[Value{kind:DICT,lock:0,data:Payload{dict:d}},Value{kind:STRING,lock:0,data:Payload{string:key_copy}},Value{kind:DICT,lock:0,data:Payload{dict:data}}];
        if !new_value.is_null() { dict_add_tv(data,c"new".as_ptr().cast(),3,new_value); }
        if !old_value.is_null() && (*old_value).kind!=UNKNOWN { dict_add_tv(data,c"old".as_ptr().cast(),3,old_value); }
        (*d).refs+=1; let head=ptr::addr_of_mut!((*d).watchers); let mut node=(*head).next; let mut any_free=false;
        while node!=head {
            let next=(*node).next; let w=watcher(node);
            if !(*w).busy && tv_dict_watcher_matches(e,w,key) {
                let mut ret=Value{kind:UNKNOWN,lock:0,data:Payload{number:0}}; (*w).busy=true;
                crate::value::expression::evaluator::retired::callback_call(ptr::addr_of_mut!((*w).callback).cast(),3,args.as_mut_ptr().cast(),(&raw mut ret).cast());
                (*w).busy=false; clear_value(&mut ret); any_free|=(*w).needs_free;
            } node=next;
        }
        if any_free {
            node=(*head).next;
            while node!=head { let next=(*node).next; let w=watcher(node); if (*w).needs_free { unlink(node); tv_dict_watcher_free(e,w); } node=next; }
        }
        dict_unref(d); clear_value(ptr::addr_of_mut!(args[1])); clear_value(ptr::addr_of_mut!(args[2]));
    }
});
expression!(tv_dict_remove, reovim_tv_dict_remove, (e, args: *mut Value, ret: *mut Value, message: *const u8) -> (), {
    // SAFETY: value ownership moves before item removal; watcher notification follows deletion as in C.
    unsafe {
        if (*args.add(2)).kind!=UNKNOWN { (crate::value::typval_retired::reovim_value_string_error)(c"E118: Too many arguments for function: %s".as_ptr().cast(),c"remove()".as_ptr().cast()); return; }
        let d=(*args).data.dict; if d.is_null() || value_check_lock(e,(*d).lock,message,crate::value::TV_TRANSLATE) { return; }
        let mut buf=[0u8;65]; let key=value_string(args.add(1),buf.as_mut_ptr()); if key.is_null() { return; }
        let item=dict_find(d,key,-1);
        if item.is_null() { (crate::value::typval_retired::reovim_value_string_error)(c"E716: Key not present in Dictionary: \"%s\"".as_ptr().cast(),key); return; }
        if crate::value::expression::evaluator::retired::hosts::reovim_expression_fixed_check((*item).flags,message,crate::value::TV_TRANSLATE) || (crate::value::typval_retired::reovim_value_readonly)((*item).flags,message,crate::value::TV_TRANSLATE) { return; }
        ptr::copy_nonoverlapping(ptr::addr_of!((*item).value),ret,1); ptr::write(ptr::addr_of_mut!((*item).value),Value{kind:UNKNOWN,lock:0,data:Payload{number:0}});
        dict_item_remove(d,item);
        let head=ptr::addr_of_mut!((*d).watchers); if (*head).next!=head { tv_dict_watcher_notify(e,d,key,ptr::null_mut(),ret); }
    }
});
expression!(f_remove, reovim_f_remove, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: dispatch selects the original removal and ownership semantics for each supported container.
    unsafe {
        let message=c"remove() argument".as_ptr().cast();
        match (*args).kind { DICT=>tv_dict_remove(e,args,ret,message),BLOB=>blob_remove(args,ret,message),LIST=>tv_list_remove(e,args,ret,message),
            _=>(crate::value::typval_retired::reovim_value_string_error)(c"E896: Argument of %s must be a List, Dictionary or Blob".as_ptr().cast(),c"remove()".as_ptr().cast()) }
    }
});
expression!(list_join_inner, reovim_list_join_inner, (e, gap: *mut GArray, l: *mut List, sep: *const u8, joins: *mut GArray) -> i32, {
    // SAFETY: echo strings transfer to Join storage; caller frees all successfully appended entries even on error.
    unsafe {
        let mut sum = 0usize;
        let mut item = first(l);
        while !item.is_null() {
            if *crate::value::host::got_int() {
                break;
            }
            let mut len = 0;
            let string = crate::value::expression::evaluator::retired::hosts::encode_tv2echo(
                ptr::addr_of_mut!((*item).value),
                &mut len,
            );
            if string.is_null() {
                return 0;
            }
            sum = sum.wrapping_add(len);
            let join = garray::reovim_ga_append_via_ptr(joins, size_of::<Join>()).cast::<Join>();
            ptr::write(
                join,
                Join {
                    string,
                    len,
                    tofree: string,
                },
            );
            (crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck)();
            item = (*item).next;
        }
        let sep_len = garray::string_len(sep);
        let join_count = (*joins).len as usize;
        if join_count >= 2 {
            sum = sum.wrapping_add(sep_len.wrapping_mul(join_count - 1));
        }
        garray::grow(gap, (sum as i32).wrapping_add(2));
        if join_count > 0 {
            let entries = core::slice::from_raw_parts((*joins).data.cast::<Join>(), join_count);
            for (i, join) in entries.iter().enumerate() {
                if *crate::value::host::got_int() {
                    break;
                }
                if i != 0 {
                    garray::concat(gap, sep, sep_len);
                }
                if !join.string.is_null() {
                    garray::concat(gap, join.string, join.len);
                }
                (crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck)();
            }
        }
        1
    }
});
expression!(tv_list_join, reovim_tv_list_join, (e, gap: *mut GArray, l: *mut List, sep: *const u8) -> i32, {
    // SAFETY: free every echo allocation in the same reverse order as the original GA_DEEP_CLEAR macro.
    unsafe {
        if list_len(l) == 0 {
            return 1;
        }
        let mut joins = empty_typed_garray::<Join>(list_len(l));
        let result = list_join_inner(e, gap, l, sep, &mut joins);
        if joins.len > 0 {
            let entries =
                core::slice::from_raw_parts(joins.data.cast::<Join>(), joins.len as usize);
            for join in entries.iter().rev() {
                crate::allocation::xfree(join.tofree.cast());
            }
        }
        garray::clear(&mut joins);
        result
    }
});
expression!(f_join, reovim_f_join, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: checked separator survives until the joined string owns its independent growarray buffer.
    unsafe {
        if (*args).kind != LIST {
            (crate::value::typval_retired::reovim_value_message)(
                c"E714: List required".as_ptr().cast(),
            );
            return;
        }
        let mut buf = [0u8; 65];
        let sep = if (*args.add(1)).kind == UNKNOWN {
            c" ".as_ptr().cast()
        } else {
            value_string(args.add(1), buf.as_mut_ptr())
        };
        (*ret).kind = STRING;
        if sep.is_null() {
            (*ret).data.string = ptr::null_mut();
            return;
        }
        let mut ga = empty_byte_garray(80);
        tv_list_join(e, &mut ga, (*args).data.list, sep);
        garray::reovim_ga_append(&mut ga, 0);
        (*ret).data.string = ga.data;
    }
});
#[inline(always)]
fn copy_temporary(from: &Value, to: &mut Value) {
    // SAFETY: `from` and `to` are disjoint valid Values; copy payload bytes for scalars or delegate owning values.
    unsafe {
        if matches!(from.kind, NUMBER | FLOAT | BOOL | SPECIAL) {
            to.kind = from.kind;
            to.lock = 0;
            ptr::copy_nonoverlapping(ptr::addr_of!(from.data), ptr::addr_of_mut!(to.data), 1);
        } else {
            value_copy(from, to);
        }
    }
}
#[inline(always)]
unsafe fn filter_map_one_mode<const MODE: i32>(
    e: &ExpressionFrame,
    tv: *mut Value,
    expr: *mut Value,
    newtv: *mut Value,
    remove: *mut bool,
) -> i32 {
    // SAFETY: the general caller retains tv_copy's type, alias and ownership contracts.
    unsafe { filter_map_one_inner::<MODE, false>(e, tv, expr, newtv, remove, 0) }
}
#[inline(always)]
unsafe fn filter_map_one_inner<const MODE: i32, const KNOWN_STRING: bool>(
    e: &ExpressionFrame,
    tv: *mut Value,
    expr: *mut Value,
    newtv: *mut Value,
    remove: *mut bool,
    string_length: usize,
) -> i32 {
    // SAFETY: temporary v:val ownership is always released; callback arguments remain borrowed as in C.
    unsafe {
        let val = e.variable(1);
        if KNOWN_STRING {
            // This caller supplies an owned string cluster; v:val still receives an independent allocation.
            (*val).kind = (*tv).kind;
            (*val).lock = 0;
            ptr::copy(ptr::addr_of!((*tv).data), ptr::addr_of_mut!((*val).data), 1);
            let string = (*tv).data.string;
            if !string.is_null() {
                (*val).data.string = duplicate(string, string_length);
            }
        } else {
            copy_temporary(&*tv, &mut *val);
        }
        (*newtv).kind = UNKNOWN;
        let result;
        if MODE == 3 && (*expr).kind == STRING {
            crate::value::expression::evaluator::retired::hosts::do_cmdline_cmd(
                (*expr).data.string,
            );
            result = i32::from(*e.did_emsg() == 0);
        } else {
            let mut argv = [empty_value(); 3];
            argv[0] = ptr::read(e.variable(0));
            argv[1] = ptr::read(val);
            if crate::value::expression::evaluator::retired::hosts::expression_evaluate(
                expr,
                false,
                argv.as_mut_ptr(),
                2,
                newtv,
            ) == 0
            {
                result = 0;
            } else if MODE == 0 {
                let mut error = false;
                let number = match (*newtv).kind {
                    NUMBER => (*newtv).data.number,
                    BOOL => i64::from((*newtv).data.small == 1),
                    SPECIAL => 0,
                    _ => value_number(newtv, &mut error),
                };
                *remove = number == 0;
                clear_value(newtv);
                result = i32::from(!error);
            } else {
                if MODE == 3 {
                    clear_value(newtv);
                }
                result = 1;
            }
        }
        clear_value(val);
        result
    }
}
expression!(filter_map_one, reovim_filter_map_one, (e, tv: *mut Value, expr: *mut Value, mode: i32, newtv: *mut Value, remove: *mut bool) -> i32, {
    // SAFETY: specialize the loop once per invocation while preserving each mode.
    unsafe { match mode {
        0 => filter_map_one_mode::<0>(e, tv, expr, newtv, remove),
        1 => filter_map_one_mode::<1>(e, tv, expr, newtv, remove),
        2 => filter_map_one_mode::<2>(e, tv, expr, newtv, remove),
        3 => filter_map_one_mode::<3>(e, tv, expr, newtv, remove),
        _ => unreachable!(),
    } }
});
#[inline(always)]
unsafe fn filter_map_list_mode<const MODE: i32>(
    e: &ExpressionFrame,
    l: *mut List,
    _name: *const u8,
    message: *const u8,
    expr: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: preserve list lock across callbacks; item links are reread after callback and watcher mutations.
    unsafe {
        if MODE == 2 {
            (*ret).kind = LIST;
            (*ret).data.list = ptr::null_mut();
        }
        if l.is_null()
            || (MODE == 0 && value_check_lock(e, (*l).lock, message, crate::value::TV_TRANSLATE))
        {
            return;
        }
        let dest = if MODE == 2 {
            list_alloc_ret(ret, -1)
        } else {
            ptr::null_mut()
        };
        let key = e.variable(0);
        (*key).kind = NUMBER;
        let prev = (*l).lock;
        if prev == 0 {
            (*l).lock = 1;
        }
        let mut index = 0i32;
        let mut item = first(l);
        while !item.is_null() {
            if MODE == 1
                && value_check_lock(e, (*item).value.lock, message, crate::value::TV_TRANSLATE)
            {
                break;
            }
            (*key).data.number = i64::from(index);
            let mut newtv = empty_value();
            let mut remove = false;
            if filter_map_one_mode::<MODE>(
                e,
                ptr::addr_of_mut!((*item).value),
                expr,
                &mut newtv,
                &mut remove,
            ) == 0
            {
                break;
            }
            if *e.did_emsg() != 0 {
                clear_value(&mut newtv);
                break;
            }
            if MODE == 1 {
                clear_value(ptr::addr_of_mut!((*item).value));
                newtv.lock = 0;
                ptr::write(ptr::addr_of_mut!((*item).value), newtv);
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
expression!(filter_map_list, reovim_filter_map_list, (e, l: *mut List, mode: i32, _name: *const u8, message: *const u8, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: specialize the loop once per invocation while preserving each mode.
    unsafe { match mode {
        0 => filter_map_list_mode::<0>(e, l, _name, message, expr, ret),
        1 => filter_map_list_mode::<1>(e, l, _name, message, expr, ret),
        2 => filter_map_list_mode::<2>(e, l, _name, message, expr, ret),
        3 => filter_map_list_mode::<3>(e, l, _name, message, expr, ret),
        _ => unreachable!(),
    } }
});
#[inline]
unsafe fn filter_map_dict_mode<const MODE: i32>(
    e: &ExpressionFrame,
    d: *mut Dict,
    _name: *const u8,
    message: *const u8,
    expr: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: locked hash slots stay stable across callbacks; value/key temporaries follow the original cleanup branches.
    unsafe {
        if MODE == 2 {
            (*ret).kind = DICT;
            (*ret).data.dict = ptr::null_mut();
        }
        if d.is_null()
            || (MODE == 0 && value_check_lock(e, (*d).lock, message, crate::value::TV_TRANSLATE))
        {
            return;
        }
        let dest = if MODE == 2 {
            dict_alloc_ret(ret);
            (*ret).data.dict
        } else {
            ptr::null_mut()
        };
        let prev = (*d).lock;
        if prev == 0 {
            (*d).lock = 1;
        }
        crate::hashtab::reovim_hash_lock(ptr::addr_of_mut!((*d).table));
        each_dict(d, |_, di| {
            if MODE == 1
                && (value_check_lock(e, (*di).value.lock, message, crate::value::TV_TRANSLATE)
                    || (crate::value::typval_retired::reovim_value_readonly)(
                        (*di).flags,
                        message,
                        crate::value::TV_TRANSLATE,
                    ))
            {
                return false;
            }
            let key = e.variable(0);
            let key_string = ptr::addr_of!((*di).key).cast::<u8>();
            clear_value(key);
            (*key).kind = STRING;
            (*key).data.string = duplicate(key_string, garray::string_len(key_string));
            let mut newtv = empty_value();
            let mut remove = false;
            let result = filter_map_one_mode::<MODE>(
                e,
                ptr::addr_of_mut!((*di).value),
                expr,
                &mut newtv,
                &mut remove,
            );
            clear_value(key);
            if result == 0 || *e.did_emsg() != 0 {
                clear_value(&mut newtv);
                return false;
            }
            if MODE == 1 {
                clear_value(ptr::addr_of_mut!((*di).value));
                newtv.lock = 0;
                ptr::write(ptr::addr_of_mut!((*di).value), newtv);
            } else if MODE == 2 {
                let result = dict_add_tv(dest, key_string, garray::string_len(key_string), &newtv);
                clear_value(&mut newtv);
                if result == 0 {
                    return false;
                }
            } else if MODE == 0 && remove {
                if crate::value::expression::evaluator::retired::hosts::reovim_expression_fixed_check((*di).flags, message, crate::value::TV_TRANSLATE)
                    || (crate::value::typval_retired::reovim_value_readonly)((*di).flags, message, crate::value::TV_TRANSLATE)
                {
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
expression!(filter_map_dict, reovim_filter_map_dict, (e, d: *mut Dict, mode: i32, _name: *const u8, message: *const u8, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: select the Native mode once, preserving callback/ownership order.
    unsafe { match mode {
        0 => filter_map_dict_mode::<0>(e, d, _name, message, expr, ret),
        1 => filter_map_dict_mode::<1>(e, d, _name, message, expr, ret),
        2 => filter_map_dict_mode::<2>(e, d, _name, message, expr, ret),
        3 => filter_map_dict_mode::<3>(e, d, _name, message, expr, ret),
        _ => unreachable!(),
    } }
});
#[inline]
unsafe fn filter_map_blob_mode<const MODE: i32>(
    e: &ExpressionFrame,
    b: *mut Blob,
    expr: *mut Value,
    message: *const u8,
    ret: *mut Value,
) {
    // SAFETY: reread length/buffer after callbacks; overlapping removals preserve forward compaction and original index values.
    unsafe {
        if MODE == 2 {
            (*ret).kind = BLOB;
            (*ret).data.blob = ptr::null_mut();
        }
        if b.is_null()
            || (MODE == 0 && value_check_lock(e, (*b).lock, message, crate::value::TV_TRANSLATE))
        {
            return;
        }
        let dest = if MODE == 2 {
            blob_copy(b, ret);
            (*ret).data.blob
        } else {
            b
        };
        let key = e.variable(0);
        (*key).kind = NUMBER;
        let prev = (*b).lock;
        if prev == 0 {
            (*b).lock = 1;
        }
        let (mut i, mut index) = (0i32, 0i32);
        while i < (*b).array.len {
            let val = i64::from(*(*b).array.data.add(i as usize));
            let mut tv = Value {
                kind: NUMBER,
                lock: 0,
                data: Payload { number: val },
            };
            (*key).data.number = i64::from(index);
            let mut newtv = empty_value();
            let mut remove = false;
            if filter_map_one_mode::<MODE>(e, &mut tv, expr, &mut newtv, &mut remove) == 0
                || *e.did_emsg() != 0
            {
                break;
            }
            if MODE != 3 {
                if !matches!(newtv.kind, NUMBER | BOOL) {
                    clear_value(&mut newtv);
                    (crate::value::typval_retired::reovim_value_message)(
                        c"E978: Invalid operation for Blob".as_ptr().cast(),
                    );
                    break;
                }
                if MODE != 0 {
                    let n = if newtv.kind == BOOL {
                        i64::from(newtv.data.small)
                    } else {
                        newtv.data.number
                    };
                    if n != val {
                        *(*dest).array.data.add(i as usize) = n as u8;
                    }
                } else if remove {
                    let cur_len = (*b).array.len as usize;
                    let slice = core::slice::from_raw_parts_mut((*b).array.data, cur_len);
                    slice.copy_within(i as usize + 1..cur_len, i as usize);
                    (*b).array.len -= 1;
                    i -= 1;
                }
            }
            index = index.wrapping_add(1);
            i += 1;
        }
        (*b).lock = prev;
    }
}
expression!(filter_map_blob, reovim_filter_map_blob, (e, b: *mut Blob, mode: i32, expr: *mut Value, message: *const u8, ret: *mut Value) -> (), {
    // SAFETY: select the Native mode once, preserving callback/ownership order.
    unsafe { match mode {
        0 => filter_map_blob_mode::<0>(e, b, expr, message, ret),
        1 => filter_map_blob_mode::<1>(e, b, expr, message, ret),
        2 => filter_map_blob_mode::<2>(e, b, expr, message, ret),
        3 => filter_map_blob_mode::<3>(e, b, expr, message, ret),
        _ => unreachable!(),
    } }
});
#[inline]
fn filter_map_string_mode<const MODE: i32>(
    e: &ExpressionFrame,
    string: &core::ffi::CStr,
    expr: &mut Value,
    ret: &mut Value,
) {
    // SAFETY: each temporary owns its cluster; callbacks and failure branches release the same values as C.
    unsafe {
        ret.kind = STRING;
        ret.data.string = ptr::null_mut();
        let key = e.variable(0);
        (*key).kind = NUMBER;
        let mut ga = empty_byte_garray(80);
        let mut p = string.as_ptr().cast::<u8>();
        let mut index = 0i32;
        while *p != 0 {
            let len = cluster(e, p);
            let mut tv = Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: duplicate(p, len),
                },
            };
            (*key).data.number = i64::from(index);
            let mut newtv = Value {
                kind: UNKNOWN,
                lock: 0,
                data: Payload { number: 0 },
            };
            let mut remove = false;
            if filter_map_one_inner::<MODE, true>(e, &mut tv, expr, &mut newtv, &mut remove, len)
                == 0
                || *e.did_emsg() != 0
            {
                clear_value(&mut newtv);
                clear_value(&mut tv);
                break;
            }
            let source = if MODE == 1 || MODE == 2 {
                if newtv.kind != STRING {
                    clear_value(&mut newtv);
                    clear_value(&mut tv);
                    (crate::value::typval_retired::reovim_value_message)(
                        c"E928: String required".as_ptr().cast(),
                    );
                    break;
                }
                newtv.data.string
            } else if MODE == 3 || !remove {
                tv.data.string
            } else {
                ptr::null_mut()
            };
            if !source.is_null() {
                // Filtering/foreach output is this frame's owned cluster, not the callback's v:val copy.
                let output_len = if MODE == 1 || MODE == 2 {
                    garray::string_len(source)
                } else {
                    len
                };
                garray::concat(&mut ga, source, output_len);
            }
            clear_value(&mut newtv);
            clear_value(&mut tv);
            index = index.wrapping_add(1);
            p = p.add(len);
        }
        garray::reovim_ga_append(&mut ga, 0);
        ret.data.string = ga.data;
    }
}
expression!(filter_map_string, reovim_filter_map_string, (e, string: *const u8, mode: i32, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: select the Native mode once, preserving callback/ownership order.
    unsafe {
        let s = core::ffi::CStr::from_ptr(string.cast());
        match mode {
            0 => filter_map_string_mode::<0>(e, s, &mut *expr, &mut *ret),
            1 => filter_map_string_mode::<1>(e, s, &mut *expr, &mut *ret),
            2 => filter_map_string_mode::<2>(e, s, &mut *expr, &mut *ret),
            3 => filter_map_string_mode::<3>(e, s, &mut *expr, &mut *ret),
            _ => unreachable!(),
        }
    }
});
expression!(filter_map, reovim_filter_map, (e, args: *mut Value, ret: *mut Value, mode: i32) -> (), {
    // SAFETY: save/restore v:key and v:val around all callbacks and merge the preexisting error state.
    unsafe {
        let (name_cstr, msg_cstr) = filter_map_labels(mode);
        let name = name_cstr.as_ptr().cast();
        let message = msg_cstr.as_ptr().cast();
        if mode != 2 && (*args).kind != STRING {
            copy_temporary(&*args, &mut *ret);
        }
        if !matches!((*args).kind, BLOB | LIST | DICT | STRING) {
            (crate::value::typval_retired::reovim_value_string_error)(
                c"E1250: Argument of %s must be a List, String, Dictionary or Blob"
                    .as_ptr()
                    .cast(),
                name,
            );
            return;
        }
        let expr = args.add(1);
        if (*expr).kind == UNKNOWN {
            return;
        }
        let mut saved_val = empty_value();
        let mut saved_key = empty_value();
        crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(
            1,
            &mut saved_val,
        );
        crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(
            0,
            &mut saved_key,
        );
        let saved_error = *e.did_emsg();
        *e.did_emsg() = 0;
        match (*args).kind {
            DICT => filter_map_dict(e, (*args).data.dict, mode, name, message, expr, ret),
            BLOB => filter_map_blob(e, (*args).data.blob, mode, expr, message, ret),
            STRING => {
                let mut buf = [0u8; 65];
                let s = value_string(args, buf.as_mut_ptr());
                filter_map_string(
                    e,
                    if s.is_null() {
                        crate::value::host::empty()
                    } else {
                        s
                    },
                    mode,
                    expr,
                    ret,
                );
            }
            LIST => filter_map_list(e, (*args).data.list, mode, name, message, expr, ret),
            _ => unreachable!(),
        }
        crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(
            0,
            &mut saved_key,
        );
        crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(
            1,
            &mut saved_val,
        );
        *e.did_emsg() |= saved_error;
    }
});
expression!(indexof_eval_expr, reovim_indexof_eval_expr, (e, expr: *mut Value) -> i64, {
    // SAFETY: arguments borrow v:key/v:val and the callback result is cleared after checked boolean conversion.
    unsafe {
        let mut argv = [empty_value(); 3];
        argv[0] = ptr::read(e.variable(0));
        argv[1] = ptr::read(e.variable(1));
        let mut result = empty_value();
        if crate::value::expression::evaluator::retired::hosts::expression_evaluate(
            expr,
            false,
            argv.as_mut_ptr(),
            2,
            &mut result,
        ) == 0
        {
            return 0;
        }
        let mut error = false;
        let found = value_number(&result, &mut error);
        clear_value(&mut result);
        if error { 0 } else { found }
    }
});
expression!(indexof_blob, reovim_indexof_blob, (e, b: *mut Blob, start: i64, expr: *mut Value) -> i64, {
    // SAFETY: callbacks can change the byte array; length and active bytes are reread on every iteration.
    unsafe {
        if b.is_null() {
            return -1;
        }
        let mut idx = resolve_blob_start_index(blob_len(b), start);
        let key = e.variable(0);
        let val = e.variable(1);
        (*key).kind = NUMBER;
        (*val).kind = NUMBER;
        let before = reovim_base::editor_globals::called_emsg();
        while idx < i64::from(blob_len(b)) {
            (*key).data.number = idx;
            (*val).data.number = i64::from(*(*b).array.data.add(idx as i32 as usize));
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
});
expression!(indexof_list, reovim_indexof_list, (e, l: *mut List, start: i64, expr: *mut Value) -> i64, {
    // SAFETY: borrow nodes until callbacks return, then follow their current links; v:val retains its own copied reference.
    unsafe {
        if l.is_null() {
            return -1;
        }
        let mut idx = 0i64;
        let mut item = first(l);
        if start != 0 {
            match resolve_list_start_index(list_len(l), start as i32) {
                Some(n) => {
                    idx = i64::from(n);
                    item = list_find(l, n);
                }
                None => {
                    idx = -1;
                    item = ptr::null_mut();
                }
            }
        }
        let key = e.variable(0);
        (*key).kind = NUMBER;
        let before = reovim_base::editor_globals::called_emsg();
        while !item.is_null() {
            (*key).data.number = idx;
            let val = e.variable(1);
            copy_temporary(&(*item).value, &mut *val);
            let found = indexof_eval_expr(e, expr) != 0;
            clear_value(val);
            if found {
                return idx;
            }
            if reovim_base::editor_globals::called_emsg() != before {
                return -1;
            }
            item = (*item).next;
            idx = idx.wrapping_add(1);
        }
        -1
    }
});
expression!(f_indexof, reovim_f_indexof, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: optional dictionary and callback checks precede saved v:var state, which is restored on every dispatch return.
    unsafe {
        (*ret).data.number = -1;
        if tv_check_for_list_or_blob_arg(e, args, 0) == 0
            || tv_check_for_string_or_func_arg(e, args, 1) == 0
            || ((*args.add(2)).kind != UNKNOWN && tv_check_for_dict_arg(e, args, 2) == 0)
        {
            return;
        }
        let expr = args.add(1);
        if ((*expr).kind == STRING
            && ((*expr).data.string.is_null() || *(*expr).data.string == 0))
            || ((*expr).kind == FUNC && (*expr).data.pointer.is_null())
        {
            return;
        }
        let start = if (*args.add(2)).kind == DICT {
            dict_get_number((*args.add(2)).data.dict, c"startidx".as_ptr().cast(), 0)
        } else {
            0
        };
        let mut val = empty_value();
        let mut key = empty_value();
        crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(
            1, &mut val,
        );
        crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(
            0, &mut key,
        );
        let error = *e.did_emsg();
        *e.did_emsg() = 0;
        (*ret).data.number = if (*args).kind == BLOB {
            indexof_blob(e, (*args).data.blob, start, expr)
        } else {
            indexof_list(e, (*args).data.list, start, expr)
        };
        crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(
            0, &mut key,
        );
        crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(
            1, &mut val,
        );
        *e.did_emsg() |= error;
    }
});
expression!(reduce_blob, reovim_reduce_blob, (e, args: *mut Value, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: scalar callback argument ownership and the original error-counter stopping condition are retained.
    unsafe {
        let b = (*args).data.blob;
        let before = reovim_base::editor_globals::called_emsg();
        let mut index = 0;
        if (*args.add(2)).kind == UNKNOWN {
            if blob_len(b) == 0 {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E998: Reduce of an empty %s with no initial value"
                        .as_ptr()
                        .cast(),
                    c"Blob".as_ptr().cast(),
                );
                return;
            }
            let initial = Value {
                kind: NUMBER,
                lock: 0,
                data: Payload {
                    number: i64::from(*(*b).array.data),
                },
            };
            copy_temporary(&initial, &mut *ret);
            index = 1;
        } else {
            if tv_check_for_number_arg(e, args, 2) == 0 {
                return;
            }
            copy_temporary(&*args.add(2), &mut *ret);
        }
        while index < blob_len(b) {
            let mut argv = [empty_value(); 3];
            argv[0] = ptr::read(ret);
            argv[1] = Value {
                kind: NUMBER,
                lock: 0,
                data: Payload {
                    number: i64::from(*(*b).array.data.add(index as usize)),
                },
            };
            if crate::value::expression::evaluator::retired::hosts::expression_evaluate(
                expr,
                true,
                argv.as_mut_ptr(),
                2,
                ret,
            ) == 0
                || reovim_base::editor_globals::called_emsg() != before
            {
                return;
            }
            index += 1;
        }
    }
});
expression!(reduce_list, reovim_reduce_list, (e, args: *mut Value, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: fixed list lock prevents mutation during callbacks; accumulator ownership moves through the borrowed argv frame.
    unsafe {
        let l = (*args).data.list;
        let before = reovim_base::editor_globals::called_emsg();
        let mut item = first(l);
        if (*args.add(2)).kind == UNKNOWN {
            if list_len(l) == 0 {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E998: Reduce of an empty %s with no initial value"
                        .as_ptr()
                        .cast(),
                    c"List".as_ptr().cast(),
                );
                return;
            }
            copy_temporary(&(*item).value, &mut *ret);
            item = (*item).next;
        } else {
            copy_temporary(&*args.add(2), &mut *ret);
        }
        if l.is_null() {
            return;
        }
        let prev = (*l).lock;
        (*l).lock = 2;
        while !item.is_null() {
            let mut argv = [empty_value(); 3];
            argv[0] = ptr::read(ret);
            argv[1] = ptr::read(ptr::addr_of!((*item).value));
            (*ret).kind = UNKNOWN;
            let result = crate::value::expression::evaluator::retired::hosts::expression_evaluate(
                expr,
                true,
                argv.as_mut_ptr(),
                2,
                ret,
            );
            clear_value(&mut argv[0]);
            if result == 0 || reovim_base::editor_globals::called_emsg() != before {
                break;
            }
            item = (*item).next;
        }
        (*l).lock = prev;
    }
});
expression!(reduce_string, reovim_reduce_string, (e, args: *mut Value, expr: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: each owned cluster and old accumulator is released after callback evaluation, preserving error exits.
    unsafe {
        let mut buf = [0u8; 65];
        let p = value_string(args, buf.as_mut_ptr());
        let mut p = if p.is_null() {
            crate::value::host::empty()
        } else {
            p
        };
        let before = reovim_base::editor_globals::called_emsg();
        if (*args.add(2)).kind == UNKNOWN {
            if *p == 0 {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E998: Reduce of an empty %s with no initial value"
                        .as_ptr()
                        .cast(),
                    c"String".as_ptr().cast(),
                );
                return;
            }
            let len = cluster(e, p);
            ptr::write(
                ret,
                Value {
                    kind: STRING,
                    lock: 0,
                    data: Payload {
                        string: duplicate(p, len),
                    },
                },
            );
            p = p.add(len);
        } else {
            if tv_check_for_string_arg(e, args, 2) == 0 {
                return;
            }
            copy_temporary(&*args.add(2), &mut *ret);
        }
        while *p != 0 {
            let mut argv = [empty_value(); 3];
            argv[0] = ptr::read(ret);
            let len = cluster(e, p);
            argv[1] = Value {
                kind: STRING,
                lock: 0,
                data: Payload {
                    string: duplicate(p, len),
                },
            };
            let result = crate::value::expression::evaluator::retired::hosts::expression_evaluate(
                expr,
                true,
                argv.as_mut_ptr(),
                2,
                ret,
            );
            clear_value(&mut argv[0]);
            clear_value(&mut argv[1]);
            if result == 0 || reovim_base::editor_globals::called_emsg() != before {
                break;
            }
            p = p.add(len);
        }
    }
});
expression!(f_reduce, reovim_f_reduce, (e, args: *mut Value, ret: *mut Value) -> (), {
    // SAFETY: callback name validation and type dispatch retain the original argument conversion/error order.
    unsafe {
        if !matches!((*args).kind,STRING|LIST|BLOB) { (crate::value::typval_retired::reovim_value_message)(c"E1098: String, List or Blob required".as_ptr().cast()); return; }
        let expr=args.add(1); let mut buf=[0u8;65];
        let name=match (*expr).kind {FUNC=>(*expr).data.string,PARTIAL=>crate::value::expression::evaluator::retired::hosts::expression_partial_name((*expr).data.pointer),_=>{let s=value_string(expr,buf.as_mut_ptr());if s.is_null(){crate::value::host::empty()}else{s}}};
        if name.is_null() || *name==0 { (crate::value::typval_retired::reovim_value_message)(c"E1132: Missing function argument".as_ptr().cast()); return; }
        match (*args).kind {LIST=>reduce_list(e,args,expr,ret),STRING=>reduce_string(e,args,expr,ret),BLOB=>reduce_blob(e,args,expr,ret),_=>unreachable!()}
    }
});

// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
expression!(f_extend, reovim_f_extend, (e, args: *mut Value, ret: *mut Value) -> (), {unsafe {extend(e,args,ret,c"extend() argument".as_ptr().cast_mut().cast(),false);}});

// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
expression!(f_extendnew, reovim_f_extendnew, (e, args: *mut Value, ret: *mut Value) -> (), {unsafe {extend(e,args,ret,c"extendnew() argument".as_ptr().cast_mut().cast(),true);}});

// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
expression!(f_filter, reovim_f_filter, (e, args: *mut Value, ret: *mut Value) -> (), {unsafe {filter_map(e,args,ret,0);}});

// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
expression!(f_map, reovim_f_map, (e, args: *mut Value, ret: *mut Value) -> (), {unsafe {filter_map(e,args,ret,1);}});

// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
expression!(f_mapnew, reovim_f_mapnew, (e, args: *mut Value, ret: *mut Value) -> (), {unsafe {filter_map(e,args,ret,2);}});

// SAFETY: Caller upholds the enclosing unsafe fn and Neovim runtime invariants.
expression!(f_foreach, reovim_f_foreach, (e, args: *mut Value, ret: *mut Value) -> (), {unsafe {filter_map(e,args,ret,3);}});

pub use crate::value::abi_types::EvalFuncData;

macro_rules! list_builtin_entry {
    ($c_name:literal, $entry:ident, $reovim:ident) => {
        /// # Safety
        /// Retains Neovim's `eval/list.c` VimLFunc C entry point contract.
        #[unsafe(export_name = $c_name)]
        pub unsafe extern "C" fn $entry(
            argvars: *mut Value,
            rettv: *mut Value,
            _fptr: EvalFuncData,
        ) {
            unsafe { $reovim(argvars, rettv) }
        }
    };
}

list_builtin_entry!("f_filter", entry_f_filter, reovim_f_filter);
list_builtin_entry!("f_map", entry_f_map, reovim_f_map);
list_builtin_entry!("f_mapnew", entry_f_mapnew, reovim_f_mapnew);
list_builtin_entry!("f_foreach", entry_f_foreach, reovim_f_foreach);
list_builtin_entry!("f_add", entry_f_add, reovim_f_add);
list_builtin_entry!("f_count", entry_f_count, reovim_f_count);
list_builtin_entry!("f_extend", entry_f_extend, reovim_f_extend);
list_builtin_entry!("f_extendnew", entry_f_extendnew, reovim_f_extendnew);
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
}
