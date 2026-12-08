//! Safe Rust boundary helpers over Neovim's `Value` (`typval_T`) union and C-owned containers.
//!
//! All `unsafe` union reads/writes and host error/allocation calls are isolated here so that
//! expression builtins (`f_abs`, `f_and`, `f_empty`, `f_len`, `f_range`, `f_srand`, etc.) and
//! internal evaluator kernels operate on safe `&Value`, `&mut Value`, and `&[Value]` slices.
use super::*;
use crate::value::{ListMut, ScalarSnapshot, ValueMut, ValueRef};
use core::ffi::CStr;
use reovim_features::safe_facade::{ListRef, TypvalMut, TypvalRef};

/// Emits a Vimscript error message on the editor main thread.
#[inline]
pub(crate) fn emit_error(msg: &CStr) {
    // SAFETY: `msg` is a valid NUL-terminated CStr on the main editor thread.
    unsafe {
        (crate::value::typval_retired::reovim_value_message)(msg.as_ptr().cast());
    }
}

/// Emits a `%d`/`%i`-formatted argument error message on the editor main thread.
#[inline]
pub(crate) fn emit_arg_error(fmt: &CStr, arg_num: i32) {
    // SAFETY: `fmt` is a valid NUL-terminated format string with one integer specifier.
    unsafe {
        crate::value::expression::evaluator::retired::hosts::reovim_expression_argument_error(
            fmt.as_ptr().cast(),
            arg_num,
        );
    }
}

/// Emits an internal error message on the editor main thread.
#[inline]
pub(crate) fn emit_internal_error(msg: &CStr) {
    // SAFETY: `msg` is a valid NUL-terminated CStr on the main editor thread.
    unsafe {
        crate::value::expression::evaluator::retired::hosts::internal_error(msg.as_ptr().cast());
    }
}

/// Reads `v` as a `f64` if `v.kind == FLOAT`.
#[inline]
pub(crate) fn as_float(v: &Value) -> Option<f64> {
    match v.scalar_snapshot() {
        Some(ScalarSnapshot::Float(f)) => Some(f),
        _ => None,
    }
}

/// Converts `v` to `f64` using Vimscript's `tv_get_float_chk`, returning `None` on error.
#[inline]
pub(crate) fn get_float_checked(v: &Value) -> Option<f64> {
    let mut out = 0.0;
    // SAFETY: `v` is a live `Value` reference and `out` is a writable `f64`.
    let ok = unsafe {
        crate::value::expression::evaluator::retired::hosts::tv_get_float_chk(v, &mut out)
    };
    ok.then_some(out)
}

/// Converts `v` to `i64` using Vimscript's `tv_get_number_chk` (ignoring error flag).
#[inline]
pub(crate) fn get_number(v: &Value) -> i64 {
    ValueRef::from_value(v).number_strict()
}

/// Converts `v` to `i64` using Vimscript's `tv_get_number_chk`, returning `(val, error)`.
#[inline]
pub(crate) fn get_number_checked(v: &Value) -> (i64, bool) {
    match ValueRef::from_value(v).number_checked() {
        Some(n) => (n, false),
        None => (0, true),
    }
}

/// Writes an integer result into a pre-initialized `NUMBER` `Value`.
#[inline]
pub(crate) fn set_number(ret: &mut Value, n: i64) {
    ret.data.number = n;
}

/// Writes a `FLOAT` result into `ret`.
#[inline]
pub(crate) fn set_float(ret: &mut Value, f: f64) {
    ret.kind = FLOAT;
    ret.data.float = f;
}

/// Writes an owned heap-allocated copy of `bytes` as a `STRING` into `ret`.
#[inline]
pub(crate) fn set_string_bytes(ret: &mut Value, bytes: &[u8]) {
    ValueMut::from_value(ret).set_bytes(bytes);
}

/// Releases any heap payload owned by `tv` and resets it to `UNKNOWN`.
#[inline]
pub(crate) fn clear_val(tv: &mut Value) {
    TypvalMut::from_mut(tv).clear();
}

/// Copies `from` into `to` without transferring lock bits (clearing scalar fast-path).
#[inline(always)]
pub(crate) fn copy_temporary(from: &Value, to: &mut Value) {
    if let Some(snapshot) = from.scalar_snapshot()
        && !matches!(snapshot, ScalarSnapshot::NullContainer(_))
    {
        *to = Value::from_scalar(snapshot, 0);
    } else {
        // SAFETY: `from` and `to` are disjoint valid `Value`s on the editor main thread.
        unsafe { value_copy(from, to) };
    }
}

/// Safe equality check over two borrowed `Value`s (`tv_equal`).
#[inline]
pub(crate) fn values_equal(a: &Value, b: &Value, ic: bool) -> bool {
    // SAFETY: `value_equal` reads `a` and `b` without mutating them on the main thread.
    unsafe { value_equal(ptr::from_ref(a).cast_mut(), ptr::from_ref(b).cast_mut(), ic) }
}

/// Safe wrapper around `eval_expr_ext` / `expression_evaluate` for 2-argument callbacks.
#[inline]
pub(crate) fn eval_expr(
    expr: &mut Value,
    is_reduce: bool,
    argv: &mut [Value; 3],
    ret: &mut Value,
) -> bool {
    // SAFETY: `expr`, `argv` (2 active args + sentinel), and `ret` are live on the main thread.
    unsafe {
        crate::value::expression::evaluator::retired::hosts::expression_evaluate(
            expr,
            is_reduce,
            argv.as_mut_ptr(),
            2,
            ret,
        ) != 0
    }
}

/// Emits `E475: Invalid argument: %s` for `v`.
#[inline]
pub(crate) fn emit_invalid_arg_val(v: &Value) {
    let mut buf = [0u8; 65];
    let s = get_string_buf(v, &mut buf).unwrap_or(c"");
    emit_string_error(c"E475: Invalid argument: %s", s);
}

/// Returns the static `E684` list-index format string.
#[inline]
pub(crate) const fn list_index_err_fmt() -> &'static CStr {
    c"E684: List index out of range: %lld"
}

/// Returns `true` when `v` does not match `expected_kind` or holds a null container pointer.
#[inline]
pub(crate) fn is_null_container(v: &Value, expected_kind: i32) -> bool {
    v.kind != expected_kind
        || v.scalar_snapshot() == Some(ScalarSnapshot::NullContainer(expected_kind))
}

/// Safe Vimscript `empty(v)` predicate matching C's exact nullable/partial rules.
#[inline]
pub(crate) fn is_empty(v: &Value) -> bool {
    match v.scalar_snapshot() {
        Some(ScalarSnapshot::Number(n)) => n == 0,
        Some(ScalarSnapshot::Float(f)) => f == 0.0,
        Some(ScalarSnapshot::Bool(b)) => b != 1,
        Some(ScalarSnapshot::Special(s)) => s == 0,
        Some(ScalarSnapshot::Unknown) => {
            emit_internal_error(c"f_empty(UNKNOWN)");
            true
        }
        Some(ScalarSnapshot::NullContainer(_)) => true,
        None => match v.kind {
            STRING => TypvalRef::from_ref(v)
                .as_nonnull_str_bytes()
                .is_none_or(<[u8]>::is_empty),
            // SAFETY: `v.kind == FUNC` guarantees `v.data.string` is the active union member.
            FUNC => unsafe { v.data.string.is_null() || *v.data.string == 0 },
            PARTIAL => false,
            LIST => list_ref(v).is_none_or(|l| l.len == 0),
            DICT => dict_ref(v).is_none_or(|d| d.table.used == 0),
            BLOB => blob_bytes(v).is_empty(),
            _ => unreachable!(),
        },
    }
}

/// Safe Vimscript `len(v)` length query; returns `None` for invalid types (caller emits E701).
#[inline]
pub(crate) fn value_len(v: &Value) -> Option<i64> {
    match v.kind {
        NUMBER | STRING => {
            let mut buf = [0u8; 65];
            let s = get_string_buf(v, &mut buf).unwrap_or(c"");
            Some(s.to_bytes().len() as i64)
        }
        LIST => Some(list_ref(v).map_or(0, |l| i64::from(l.len))),
        BLOB => Some(blob_bytes(v).len() as i64),
        DICT => Some(dict_ref(v).map_or(0, |d| d.table.used as i64)),
        _ => None,
    }
}

/// Safe Vimscript `non_zero_arg(v)` predicate.
#[inline]
pub(crate) fn is_non_zero(v: &Value) -> bool {
    match v.scalar_snapshot() {
        Some(ScalarSnapshot::Number(n)) => n != 0,
        Some(ScalarSnapshot::Bool(b)) => b == 1,
        _ => TypvalRef::from_ref(v)
            .as_nonnull_str_bytes()
            .is_some_and(|b| !b.is_empty()),
    }
}

#[inline]
fn emit_type_error(msg: *const u8) -> bool {
    // SAFETY: `msg` is a valid NUL-terminated static diagnostic string from `num_error_for`/`str_error_for`.
    unsafe {
        (crate::value::typval_retired::reovim_value_message)(msg);
    }
    false
}

/// Safe Vimscript `tv_check_num(v)` check (emits diagnostic on invalid type).
#[inline]
pub(crate) fn check_num(v: &Value) -> bool {
    matches!(v.kind, NUMBER | BOOL | SPECIAL | STRING)
        || emit_type_error(crate::value::host::num_error_for(v.kind))
}

/// Safe Vimscript `tv_check_str(v)` check (emits diagnostic on invalid type).
#[inline]
pub(crate) fn check_str(v: &Value) -> bool {
    matches!(v.kind, NUMBER | FLOAT | BOOL | SPECIAL | STRING)
        || emit_type_error(crate::value::host::str_error_for(v.kind))
}

/// Safe wrapper over `tv_check_for_opt_bool_arg` for typed `&[Value]` slices.
#[inline]
pub(crate) fn check_opt_bool_arg(args: &[Value], idx: usize) -> bool {
    match args.get(idx) {
        None => true,
        Some(v) if v.kind == UNKNOWN => true,
        Some(v) => {
            argument::<{ (1 << BOOL) | (1 << NUMBER) }, true>(
                v,
                idx as i32,
                c"E1212: Bool required for argument %d",
            ) != 0
        }
    }
}

/// Safe deep-copy into `dst`, allocating a fresh copy ID when `use_copy_id` is true.
#[inline]
pub(crate) fn deep_copy_into(src: &mut Value, dst: &mut Value, ref_copy: bool, use_copy_id: bool) {
    // SAFETY: `src` and `dst` are valid `Value` references on the editor main thread.
    unsafe {
        let id = if use_copy_id {
            crate::value::expression::evaluator::retired::get_copyID()
        } else {
            0
        };
        crate::value::host::deep_copy(ptr::null(), src, dst, ref_copy, id);
    }
}

/// Safe wrapper over `reovim_utf_char2bytes` returning the encoded UTF-8 byte slice.
#[inline]
pub(crate) fn encode_utf_char(ch: i32, buf: &mut [u8; 7]) -> &[u8] {
    // SAFETY: `buf` has 7 writable bytes, exceeding the maximum UTF-8 sequence length (6).
    let len = unsafe { crate::unicode::reovim_utf_char2bytes(ch, buf.as_mut_ptr()) as usize };
    &buf[..len.min(buf.len())]
}

/// Safe PRNG seed query (`srand()` with no arguments).
#[inline]
pub(crate) fn random_seed_u32() -> u32 {
    let mut seed = 0u32;
    crate::value::expression::evaluator::retired::hosts::reovim_expression_seed(&mut seed);
    seed
}

/// Emits a `%s`-formatted string error message on the editor main thread.
#[inline]
pub(crate) fn emit_string_error(fmt: &CStr, arg: &CStr) {
    // SAFETY: `fmt` and `arg` are valid NUL-terminated CStrs on the main editor thread.
    unsafe {
        (crate::value::typval_retired::reovim_value_string_error)(
            fmt.as_ptr().cast(),
            arg.as_ptr().cast(),
        );
    }
}

/// Converts a C `argvars` array terminated by `UNKNOWN` (up to `MAX_FUNC_ARGS = 20`) into `&mut [Value]`.
///
/// # Safety
/// `argvars` must point to an `UNKNOWN`-terminated array of live `Value`s.
#[inline]
pub(crate) unsafe fn argvars_slice_mut<'a>(argvars: *mut Value) -> &'a mut [Value] {
    // SAFETY: Caller guarantees `argvars` is `UNKNOWN`-terminated within 20 slots.
    unsafe {
        let mut len = 0usize;
        while len < 20 && (*argvars.add(len)).kind != UNKNOWN {
            len += 1;
        }
        core::slice::from_raw_parts_mut(argvars, len)
    }
}

/// Returns `true` iff `dict_val` is a non-null `DICT` containing `key_val` (converted as string).
#[inline]
pub(crate) fn dict_has_key(dict_val: &Value, key_val: &Value) -> bool {
    let Some(d) = dict_ref(dict_val) else {
        return false;
    };
    let mut buf = [0u8; 65];
    let key = get_string_buf(key_val, &mut buf).unwrap_or(c"");
    // SAFETY: `d` is a live `Dict` and `key` is a valid NUL-terminated `CStr`.
    unsafe { !dict_find(ptr::from_ref(d).cast_mut(), key.as_ptr().cast(), -1).is_null() }
}

/// Converts a `LIST` of integer codepoints into an owned UTF-8 `Vec<u8>`.
#[inline]
pub(crate) fn list_codepoints_to_bytes(list_val: &Value) -> Option<Vec<u8>> {
    if list_val.kind != LIST {
        return None;
    }
    let Some(l) = list_ref(list_val) else {
        return Some(Vec::new());
    };
    let mut out = Vec::new();
    for item in ListRef::from_ref(l).iter() {
        let (n, _) = get_number_checked(item.as_raw());
        let n = n as i32;
        if (0..128).contains(&n) {
            out.push(n as u8);
        } else {
            let mut buf = [0u8; 7];
            out.extend_from_slice(encode_utf_char(n, &mut buf));
        }
    }
    Some(out)
}

/// Emits a `%ld`/`%d`-formatted numeric error message on the editor main thread.
#[inline]
pub(crate) fn emit_number_error(fmt: &CStr, n: i64) {
    // SAFETY: `fmt` is a valid NUL-terminated CStr on the main editor thread.
    unsafe {
        (crate::value::typval_retired::reovim_value_number_error)(fmt.as_ptr().cast(), n);
    }
}

/// Converts `v` to a `&CStr` via `tv_get_string` (never fails, returns `c""` on error).
#[inline]
pub(crate) fn get_string(v: &Value) -> &CStr {
    // SAFETY: `v` is a live `Value` reference; `tv_get_string` returns a live NUL-terminated string.
    unsafe {
        let p = crate::value::typval_retired::entry_tv_get_string(ptr::from_ref(v));
        if p.is_null() {
            c""
        } else {
            CStr::from_ptr(p.cast())
        }
    }
}

/// Converts `v` to a `&CStr` via `tv_get_string_chk`, returning `None` on type error.
#[inline]
pub(crate) fn get_string_checked(v: &Value) -> Option<&CStr> {
    // SAFETY: `v` is a live `Value` reference; non-null return is NUL-terminated.
    unsafe {
        let p = crate::value::typval_retired::entry_tv_get_string_chk(ptr::from_ref(v));
        (!p.is_null()).then(|| CStr::from_ptr(p.cast()))
    }
}

/// Converts `v` to a `&CStr` using caller-supplied `buf` for numeric conversions; `None` on error.
#[inline]
pub(crate) fn get_string_buf<'a>(v: &'a Value, buf: &'a mut [u8; 65]) -> Option<&'a CStr> {
    // SAFETY: `v` is a live `Value` and `buf` provides 65 writable bytes for numeric formatting.
    unsafe {
        let p = value_string(v, buf.as_mut_ptr());
        (!p.is_null()).then(|| CStr::from_ptr(p.cast()))
    }
}

/// Converts `v` to `(bool_val, error)` via `tv_get_bool_chk`.
#[inline]
pub(crate) fn get_bool_checked(v: &Value) -> (i64, bool) {
    let mut error = false;
    // SAFETY: `v` is a live `Value` reference and `error` is a writable `bool`.
    let n = unsafe {
        crate::value::typval_retired::entry_tv_get_bool_chk(ptr::from_ref(v), &mut error)
    };
    (n, error)
}

/// Safe wrapper over `tv_check_for_string_arg` for typed `&[Value]` slices.
#[inline]
pub(crate) fn check_string_arg(args: &[Value], idx: usize) -> bool {
    match args.get(idx) {
        Some(v) => {
            argument::<{ 1 << STRING }, false>(
                v,
                idx as i32,
                c"E1174: String required for argument %d",
            ) != 0
        }
        None => false,
    }
}

/// Safe wrapper over `tv_check_for_number_arg` for typed `&[Value]` slices.
#[inline]
pub(crate) fn check_number_arg(args: &[Value], idx: usize) -> bool {
    match args.get(idx) {
        Some(v) => {
            argument::<{ 1 << NUMBER }, false>(
                v,
                idx as i32,
                c"E1210: Number required for argument %d",
            ) != 0
        }
        None => false,
    }
}

/// Safe wrapper over `tv_check_for_dict_arg` for typed `&[Value]` slices.
#[inline]
pub(crate) fn check_dict_arg(args: &[Value], idx: usize) -> bool {
    match args.get(idx) {
        Some(v) => {
            argument::<{ 1 << DICT }, false>(
                v,
                idx as i32,
                c"E1206: Dictionary required for argument %d",
            ) != 0
        }
        None => false,
    }
}

/// Safe query for `secure` / sandbox write protection.
#[inline]
pub(crate) fn is_secure() -> bool {
    // SAFETY: Single-threaded editor runtime; `secure` flag is initialized.
    unsafe { crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure() }
}

/// Safe query for evaluator `aborting()`.
#[inline]
pub(crate) fn is_aborting() -> bool {
    // SAFETY: Single-threaded editor runtime; aborting state is initialized.
    unsafe { crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting() }
}

/// Safe wrapper over `update_force_abort()`.
#[inline]
pub(crate) fn update_force_abort() {
    // SAFETY: Single-threaded editor runtime; force-abort state is initialized.
    unsafe { crate::upcalls_features::reovim_upcall_feat_ex_update_force_abort() }
}

/// Safe wrapper over `os_fast_breakcheck()`.
#[inline]
pub(crate) fn fast_breakcheck() {
    // SAFETY: Single-threaded editor runtime; breakcheck state is initialized.
    unsafe { crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck() }
}

/// Safe handle to a newly-allocated return `List` stored inside `ret`.
pub(crate) struct ListOut<'a> {
    list: Option<ListMut<'a>>,
}

impl<'a> ListOut<'a> {
    #[inline]
    pub(crate) fn alloc_ret(ret: &'a mut Value, capacity: isize) -> Self {
        // SAFETY: `ret` is a valid writable `Value` on the editor main thread.
        let list = unsafe { ListMut::from_raw(list_alloc_ret(ret, capacity)) };
        Self { list }
    }

    #[inline]
    pub(crate) fn push_number(&mut self, n: i64) {
        if let Some(list) = &mut self.list {
            list.append_number(n);
        }
    }
}

/// RAII scope saving `v:val`, `v:key`, and `did_emsg` around callback loops (`filter`/`map`/`indexof`).
pub(crate) struct SavedKeyValScope<'a> {
    frame: &'a ExpressionFrame,
    saved_val: Value,
    saved_key: Value,
    saved_error: i32,
}

impl<'a> SavedKeyValScope<'a> {
    #[inline]
    pub(crate) fn enter(frame: &'a ExpressionFrame) -> Self {
        let mut saved_val = empty_value();
        let mut saved_key = empty_value();
        // SAFETY: `saved_val` and `saved_key` are initialized `Value` slots on the main thread.
        unsafe {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(
                1,
                &mut saved_val,
            );
            crate::value::expression::evaluator::retired::hosts::reovim_expression_prepare_var(
                0,
                &mut saved_key,
            );
        }
        let saved_error = frame.with_did_emsg(|d| {
            let prev = *d;
            *d = 0;
            prev
        });
        Self {
            frame,
            saved_val,
            saved_key,
            saved_error,
        }
    }
}

impl Drop for SavedKeyValScope<'_> {
    #[inline]
    fn drop(&mut self) {
        // SAFETY: `saved_key` and `saved_val` hold values produced by `reovim_expression_prepare_var`.
        unsafe {
            crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(
                0,
                &mut self.saved_key,
            );
            crate::value::expression::evaluator::retired::hosts::reovim_expression_restore_var(
                1,
                &mut self.saved_val,
            );
        }
        self.frame.with_did_emsg(|d| *d |= self.saved_error);
    }
}

/// Reads the bytes of a `BLOB` `Value`, returning `&[]` when null or empty.
#[inline]
pub(crate) fn blob_bytes(v: &Value) -> &[u8] {
    if is_null_container(v, BLOB) {
        return &[];
    }
    // SAFETY: `v.kind == BLOB` and `!v.data.blob.is_null()`; `array.data` is valid for `len` bytes.
    unsafe {
        let b = v.data.blob;
        let len = blob_len(b);
        if len <= 0 {
            &[]
        } else {
            core::slice::from_raw_parts((*b).array.data, len as usize)
        }
    }
}

/// Runs `f` with a mutable borrow of the `Blob` payload inside `v` when non-null.
#[inline]
pub(crate) fn with_blob_mut<R>(v: &Value, f: impl FnOnce(&mut Blob) -> R) -> Option<R> {
    if is_null_container(v, BLOB) {
        return None;
    }
    // SAFETY: `v.kind == BLOB` and `!v.data.blob.is_null()` on the single-threaded editor runtime.
    Some(f(unsafe { &mut *v.data.blob }))
}

/// Returns a mutable byte slice over a borrowed `Blob`'s active storage.
#[inline]
pub(crate) fn blob_bytes_mut(b: &mut Blob) -> &mut [u8] {
    if b.array.len <= 0 || b.array.data.is_null() {
        &mut []
    } else {
        // SAFETY: `b.array.data` is valid for `b.array.len` bytes.
        unsafe { core::slice::from_raw_parts_mut(b.array.data, b.array.len as usize) }
    }
}

/// Inserts `byte` at byte index `before` in `b`, growing its backing `GArray`.
#[inline]
pub(crate) fn blob_insert_byte_at(b: &mut Blob, before: usize, byte: u8) {
    let len = b.array.len.max(0) as usize;
    // SAFETY: grows `b.array` by 1 byte and shifts `before..len` right by 1 slot.
    unsafe {
        garray::grow(ptr::addr_of_mut!(b.array), 1);
        let slice = core::slice::from_raw_parts_mut(b.array.data, len + 1);
        slice.copy_within(before..len, before + 1);
        slice[before] = byte;
        b.array.len += 1;
    }
}

/// Removes a byte or byte range from a `BLOB` argument slice using Neovim's `blob_remove`.
#[inline]
pub(crate) fn blob_remove_val(args: &[Value], ret: &mut Value, msg: &CStr) {
    let mut raw_args = [
        args[0],
        args[1],
        args.get(2).copied().unwrap_or_else(empty_value),
        empty_value(),
    ];
    // SAFETY: `raw_args` is `UNKNOWN`-terminated and `ret`/`msg` are valid on the main thread.
    unsafe { blob_remove(raw_args.as_mut_ptr(), ret, msg.as_ptr().cast()) };
}

/// Reads the editor-wide `got_int` interrupt flag.
#[inline]
pub(crate) fn got_int_flag() -> bool {
    // SAFETY: `got_int` points to the initialized main-thread interrupt flag.
    unsafe { *crate::value::host::got_int() }
}

/// Appends a borrowed `Value` onto a mutable `ListMut`.
#[inline]
pub(crate) fn list_append_val(list: &mut ListMut<'_>, val: &Value) {
    // SAFETY: `list.as_ptr()` is a live `List` and `val` is a borrowed `Value`.
    unsafe { list_append_tv(list.as_ptr(), val) };
}

/// Inserts `item` into `list_val` before `before` (or at the end when `None`).
#[inline]
pub(crate) fn list_insert_at(list_val: &Value, item: &Value, before: Option<i64>) -> bool {
    if is_null_container(list_val, LIST) {
        return false;
    }
    // SAFETY: `!is_null_container(list_val, LIST)` guarantees `list_val.data.list` is live; `item` is borrowed.
    unsafe {
        let l = list_val.data.list;
        match before {
            None => {
                list_insert_tv(l, item, ptr::null_mut());
                true
            }
            Some(pos) if pos == i64::from(list_len(l)) => {
                list_insert_tv(l, item, ptr::null_mut());
                true
            }
            Some(pos) => {
                let p = list_find(l, pos as i32);
                if p.is_null() {
                    false
                } else {
                    list_insert_tv(l, item, p);
                    true
                }
            }
        }
    }
}

/// Borrows the underlying `&List` of a non-null `LIST` `Value`.
#[inline]
pub(crate) fn list_ref(v: &Value) -> Option<&List> {
    let l = TypvalRef::from_ref(v).as_list_ptr()?;
    // SAFETY: `as_list_ptr` returned a non-null `List` pointer from a live `LIST` `Value`.
    Some(unsafe { &*l })
}

/// Non-mutating iterator over `&Value` elements of a Vimscript `List`.
pub(crate) struct ListIter<'a> {
    next: *const ListItem,
    _life: core::marker::PhantomData<&'a Value>,
}

impl<'a> ListIter<'a> {
    #[inline]
    pub(crate) fn from_val(v: &'a Value) -> Self {
        Self {
            next: list_ref(v).map_or(ptr::null(), |l| l.first.cast_const()),
            _life: core::marker::PhantomData,
        }
    }

    #[inline]
    pub(crate) fn from_index(v: &'a Value, idx: i32) -> Option<Self> {
        if value_len(v).unwrap_or(0) == 0 {
            return Some(Self {
                next: ptr::null(),
                _life: core::marker::PhantomData,
            });
        }
        // SAFETY: `v.kind == LIST` and non-empty; `list_find` caches valid index.
        let item = unsafe { list_find(v.data.list, idx).cast_const() };
        if item.is_null() {
            None
        } else {
            Some(Self {
                next: item,
                _life: core::marker::PhantomData,
            })
        }
    }
}

impl<'a> Iterator for ListIter<'a> {
    type Item = &'a Value;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.next.is_null() {
            return None;
        }
        // SAFETY: `self.next` points to a live `ListItem` during non-mutating traversal.
        unsafe {
            let item = &*self.next;
            self.next = item.next.cast_const();
            Some(&item.value)
        }
    }
}

/// Returns the lock level of a `LIST` `Value` (`2` when null).
#[inline]
pub(crate) fn list_lock_val(v: &Value) -> i32 {
    list_ref(v).map_or(2, |l| l.lock)
}

/// Borrows the underlying `&Dict` of a non-null `DICT` `Value`.
#[inline]
pub(crate) fn dict_ref(v: &Value) -> Option<&Dict> {
    let d = TypvalRef::from_ref(v).as_dict_ptr()?;
    // SAFETY: `as_dict_ptr` returned a non-null `Dict` pointer from a live `DICT` `Value`.
    Some(unsafe { &*d })
}

/// Returns the lock level of a `DICT` `Value` (`2` when null).
#[inline]
pub(crate) fn dict_lock_val(v: &Value) -> i32 {
    dict_ref(v).map_or(2, |d| d.lock)
}

/// Iterates over entries of a non-null `DICT` `Value` without mutating it.
#[inline]
pub(crate) fn for_each_dict(v: &Value, mut visit: impl FnMut(&CStr, &Value) -> bool) {
    let Some(d) = dict_ref(v) else {
        return;
    };
    // SAFETY: `d` is a live `Dict`; borrows each occupied slot sequentially.
    unsafe {
        each_dict(ptr::from_ref(d).cast_mut(), |_, di| {
            let key = CStr::from_ptr(ptr::addr_of!((*di).key).cast());
            visit(key, &(*di).value)
        });
    }
}

/// Adds a string entry (`key -> val`) to a live mutable Vimscript dictionary.
#[inline]
pub(crate) fn dict_add_bytes(dict: &mut crate::value::DictMut<'_>, key: &[u8], val: &[u8]) {
    // SAFETY: `dict` is a live `DictMut` and `key`/`val` are valid byte slices.
    unsafe {
        crate::value::reovim_tv_dict_add_str_len(
            dict.as_ptr(),
            key.as_ptr(),
            key.len(),
            val.as_ptr(),
            val.len() as i32,
        );
    }
}

/// Adds a NUL-terminated C string entry (`key -> val`) to a live mutable Vimscript dictionary.
#[inline]
pub(crate) fn dict_add_cstr(dict: &mut crate::value::DictMut<'_>, key: &[u8], val: &CStr) {
    dict_add_bytes(dict, key, val.to_bytes());
}
