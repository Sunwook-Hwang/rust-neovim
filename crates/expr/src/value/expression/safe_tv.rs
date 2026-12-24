//! Safe Rust boundary helpers over Neovim's `Value` (`typval_T`) union and C-owned containers.
//!
//! All `unsafe` union reads/writes and host error/allocation calls are isolated here so that
//! expression builtins (`f_abs`, `f_and`, `f_empty`, `f_len`, `f_range`, `f_srand`, etc.) and
//! internal evaluator kernels operate on safe `&Value`, `&mut Value`, and `&[Value]` slices.
use super::*;
use crate::value::{ListMut, ScalarSnapshot, ValueMut, ValueRef};
use core::ffi::CStr;
use reovim_features::safe_facade::{ListRef, TypvalMut, TypvalRef};

#[derive(Clone, Copy)]
enum ErrorArg<'a> {
    String(&'a [u8]),
    Signed(i64),
}

fn push_truncated(dst: &mut [u8], pos: &mut usize, bytes: &[u8]) {
    let max_len = dst.len().saturating_sub(1);
    let take = bytes.len().min(max_len.saturating_sub(*pos));
    dst[*pos..*pos + take].copy_from_slice(&bytes[..take]);
    *pos += take;
}

fn format_error_cstr<'a>(buf: &'a mut [u8; 1025], fmt: &[u8], arg: ErrorArg<'_>) -> &'a CStr {
    let max_len = buf.len() - 1;
    let mut pos = 0usize;
    let mut num_buf = [0u8; 22];
    let mut replaced = false;
    let mut i = 0usize;
    while i < fmt.len() && pos < max_len {
        if fmt[i] == b'%' {
            if fmt.get(i + 1) == Some(&b'%') {
                push_truncated(buf, &mut pos, b"%");
                i += 2;
                continue;
            }
            if !replaced {
                let spec = match arg {
                    ErrorArg::String(s) if fmt.get(i + 1) == Some(&b's') => Some((2, s)),
                    ErrorArg::Signed(n) => {
                        let rest = &fmt[i..];
                        // C reads `%d` as an `int`: a wider value prints its low 32 bits.
                        let (len, value) = if rest.starts_with(b"%d") || rest.starts_with(b"%i") {
                            (2, i64::from(n as i32))
                        } else if rest.starts_with(b"%ld") || rest.starts_with(b"%li") {
                            (3, n)
                        } else if rest.starts_with(b"%lld") || rest.starts_with(b"%lli") {
                            (4, n)
                        } else {
                            (0, n)
                        };
                        (len != 0).then(|| {
                            let digits = crate::value::format_i64_into(&mut num_buf, value);
                            (len, &num_buf[..digits])
                        })
                    }
                    _ => None,
                };
                if let Some((len, arg_bytes)) = spec {
                    push_truncated(buf, &mut pos, arg_bytes);
                    i += len;
                    replaced = true;
                    continue;
                }
            }
        }
        let next = fmt[i..]
            .iter()
            .position(|&b| b == b'%')
            .map_or(fmt.len(), |off| if off == 0 { i + 1 } else { i + off });
        push_truncated(buf, &mut pos, &fmt[i..next]);
        i = next;
    }
    buf[pos] = 0;
    CStr::from_bytes_until_nul(&buf[..=pos]).unwrap_or(c"")
}

/// Formats the one `%d`, `%i`, `%ld` or `%lld` of `fmt` as `number`.
pub(crate) fn format_number<'a>(buf: &'a mut [u8; 1025], fmt: &[u8], number: i64) -> &'a CStr {
    format_error_cstr(buf, fmt, ErrorArg::Signed(number))
}

/// Emits a Vimscript error message on the editor main thread.
#[inline]
pub(crate) fn emit_error(msg: &CStr) {
    crate::message::emsg_cstr(msg);
}

/// Emits a `%d`/`%i`-formatted argument error message on the editor main thread.
#[inline]
pub(crate) fn emit_arg_error(fmt: &CStr, arg_num: i32) {
    emit_number_error(fmt, i64::from(arg_num));
}

/// Emits an internal error message on the editor main thread.
#[inline]
pub(crate) fn emit_internal_error(msg: &CStr) {
    let mut buf = [0u8; 1025];
    let formatted = format_error_cstr(
        &mut buf,
        b"E685: Internal error: %s",
        ErrorArg::String(msg.to_bytes()),
    );
    crate::message::iemsg_cstr(formatted);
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
    match v.scalar_snapshot() {
        Some(ScalarSnapshot::Float(f)) => Some(f),
        Some(ScalarSnapshot::Number(n)) => Some(n as f64),
        _ => {
            emit_error(c"E808: Number or Float required");
            None
        }
    }
}

/// Converts `v` to `i64` using `tv_get_number_chk(tv, NULL)`: `-1` on error.
#[inline]
pub(crate) fn number_or_minus_one(v: &Value) -> i64 {
    ValueRef::from_value(v).number_or_minus_one()
}

/// Converts `v` to `i64` like `tv_get_number`: a value of the wrong type reports its error and
/// counts as `0`, not as the `-1` of [`number_or_minus_one`].
#[inline]
pub(crate) fn number_or_zero(v: &Value) -> i64 {
    get_number_checked(v).0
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

/// Appends `tail` to the string `a` owns, growing its allocation in place. False, with `a` as it
/// was, when `a` holds no string.
pub(crate) fn append_string(a: &mut Value, tail: &CStr) -> bool {
    if a.kind != STRING {
        return false;
    }
    let tail = tail.to_bytes_with_nul();
    // SAFETY: a STRING value owns its NUL-terminated `xmalloc` string or holds null; `tail` cannot
    // lie in it, which `a` borrows exclusively.
    unsafe {
        if a.data.string.is_null() {
            return false;
        }
        let len = garray::string_len(a.data.string);
        let grown = evaluator::retired::hosts::xrealloc(a.data.string.cast(), len + tail.len())
            .cast::<u8>();
        ptr::copy_nonoverlapping(tail.as_ptr(), grown.add(len), tail.len());
        a.data.string = grown;
    }
    true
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
        from.clone_into(to);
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

/// Safe Vimscript `tv_check_num(v)` check (emits diagnostic on invalid type).
#[inline]
pub(crate) fn check_num(v: &Value) -> bool {
    let msg = match v.kind {
        NUMBER | BOOL | SPECIAL | STRING => return true,
        UNKNOWN => c"E685: using an invalid value as a Number",
        FUNC | PARTIAL => c"E703: Using a Funcref as a Number",
        LIST => c"E745: Using a List as a Number",
        DICT => c"E728: Using a Dictionary as a Number",
        FLOAT => c"E805: Using a Float as a Number",
        BLOB => c"E974: Using a Blob as a Number",
        _ => return false,
    };
    emit_error(msg);
    false
}

/// Safe Vimscript `tv_check_str(v)` check (emits diagnostic on invalid type).
#[inline]
pub(crate) fn check_str(v: &Value) -> bool {
    let msg = match v.kind {
        NUMBER | FLOAT | BOOL | SPECIAL | STRING => return true,
        UNKNOWN => c"E908: Using an invalid value as a String",
        FUNC | PARTIAL => c"E729: Using a Funcref as a String",
        LIST => c"E730: Using a List as a String",
        DICT => c"E731: Using a Dictionary as a String",
        BLOB => c"E976: Using a Blob as a String",
        _ => return false,
    };
    emit_error(msg);
    false
}

/// Safe wrapper over `tv_check_for_opt_bool_arg` for typed `&[Value]` slices.
#[inline]
pub(crate) fn check_opt_bool_arg(args: &[Value], idx: usize) -> bool {
    match args.get(idx) {
        None => true,
        Some(v) => ArgType::Bool.check_optional(v, idx),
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

/// Safe wrapper over `char2bytes_slice` returning the encoded UTF-8 byte slice.
#[inline]
pub(crate) fn encode_utf_char(ch: i32, buf: &mut [u8; 7]) -> &[u8] {
    let len = reovim_base::unicode::char2bytes_slice(ch, buf);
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
    let mut buf = [0u8; 1025];
    let formatted = format_error_cstr(&mut buf, fmt.to_bytes(), ErrorArg::String(arg.to_bytes()));
    crate::message::emsg_cstr(formatted);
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
    d.find_item(key.to_bytes()).is_some()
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
    let mut buf = [0u8; 1025];
    let formatted = format_error_cstr(&mut buf, fmt.to_bytes(), ErrorArg::Signed(n));
    crate::message::emsg_cstr(formatted);
}

/// Converts `v` to a `&CStr` via `tv_get_string` (never fails, returns `c""` on error).
#[inline]
pub(crate) fn get_string(v: &Value) -> &CStr {
    // SAFETY: `v` is a live `Value` reference; `tv_get_string` returns a live NUL-terminated string.
    unsafe {
        let p = crate::value::control::reovim_value_get_string(ptr::from_ref(v));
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
        let p = crate::value::control::reovim_value_string_checked(ptr::from_ref(v));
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
    get_number_checked(v)
}

/// Safe wrapper over `tv_check_for_string_arg` for typed `&[Value]` slices.
#[inline]
pub(crate) fn check_string_arg(args: &[Value], idx: usize) -> bool {
    match args.get(idx) {
        Some(v) => ArgType::String.check(v, idx),
        None => false,
    }
}

/// Safe wrapper over `tv_check_for_number_arg` for typed `&[Value]` slices.
#[inline]
pub(crate) fn check_number_arg(args: &[Value], idx: usize) -> bool {
    match args.get(idx) {
        Some(v) => ArgType::Number.check(v, idx),
        None => false,
    }
}

/// Safe wrapper over `tv_check_for_dict_arg` for typed `&[Value]` slices.
#[inline]
pub(crate) fn check_dict_arg(args: &[Value], idx: usize) -> bool {
    match args.get(idx) {
        Some(v) => ArgType::Dict.check(v, idx),
        None => false,
    }
}

/// Safe query for `secure` / sandbox write protection.
#[inline]
pub(crate) fn is_secure() -> bool {
    crate::upcalls_l4_eval::reovim_upcall_l4e_write_secure()
}

/// Safe query for evaluator `aborting()`.
#[inline]
pub(crate) fn is_aborting() -> bool {
    reovim_features::reovim_upcall_feat_ex_aborting()
}

/// Safe wrapper over `update_force_abort()`.
#[inline]
pub(crate) fn update_force_abort() {
    reovim_features::reovim_upcall_feat_ex_update_force_abort();
}

/// Safe wrapper over `os_fast_breakcheck()`.
#[inline]
pub(crate) fn fast_breakcheck() {
    crate::upcalls_l5_input::reovim_upcall_l5i_os_fast_breakcheck()
}

/// Safe handle to a newly-allocated return `List` stored inside `ret`.
pub(crate) struct ListOut<'a> {
    list: Option<ListMut<'a>>,
}

impl<'a> ListOut<'a> {
    #[inline]
    pub(crate) fn alloc_ret(ret: &'a mut Value, capacity: isize) -> Self {
        Self {
            list: ret.alloc_list(capacity),
        }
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
        let saved_error = reovim_base::editor_globals::take_did_emsg();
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
        reovim_base::editor_globals::set_did_emsg(
            reovim_base::editor_globals::did_emsg() | self.saved_error,
        );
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
    v.as_dict()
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
    let clamped = val.split(|&b| b == 0).next().unwrap_or(val);
    let _ = dict.add_string(key, clamped);
}

/// Adds a NUL-terminated C string entry (`key -> val`) to a live mutable Vimscript dictionary.
#[inline]
pub(crate) fn dict_add_cstr(dict: &mut crate::value::DictMut<'_>, key: &[u8], val: &CStr) {
    dict_add_bytes(dict, key, val.to_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_error_cstr_formats_strings_numbers_escapes_and_truncates() {
        let mut buf = [0u8; 1025];
        assert_eq!(
            format_error_cstr(
                &mut buf,
                b"E475: Invalid argument: %s",
                ErrorArg::String(b"foo")
            ),
            c"E475: Invalid argument: foo"
        );
        assert_eq!(
            format_error_cstr(&mut buf, b"100%% of %lld items (%d)", ErrorArg::Signed(-42)),
            c"100% of -42 items (%d)"
        );
        assert_eq!(
            format_error_cstr(
                &mut buf,
                b"E1210: Number required for argument %d",
                ErrorArg::Signed(3)
            ),
            c"E1210: Number required for argument 3"
        );
        assert_eq!(
            format_error_cstr(&mut buf, b"Bool: %d", ErrorArg::Signed(4_294_967_297)),
            c"Bool: 1"
        );
        assert_eq!(
            format_error_cstr(&mut buf, b"range: %lld", ErrorArg::Signed(4_294_967_297)),
            c"range: 4294967297"
        );
        let long_arg = [b'x'; 1100];
        let truncated = format_error_cstr(&mut buf, b"prefix:%s", ErrorArg::String(&long_arg));
        assert_eq!(truncated.to_bytes().len(), 1024);
        assert!(truncated.to_bytes().starts_with(b"prefix:xxxx"));
    }

    #[test]
    fn scalar_helpers_and_encode_utf_char_are_pure_safe() {
        let mut num = Value::from_scalar(ScalarSnapshot::Number(0), 0);
        set_number(&mut num, 42);
        assert_eq!(num.scalar_snapshot(), Some(ScalarSnapshot::Number(42)));
        assert_eq!(as_float(&num), None);
        assert!(!is_empty(&num));
        assert!(is_non_zero(&num));

        let mut flt = empty_value();
        set_float(&mut flt, 1.5);
        assert_eq!(as_float(&flt), Some(1.5));

        let mut copied = empty_value();
        copy_temporary(&num, &mut copied);
        assert_eq!(copied.scalar_snapshot(), Some(ScalarSnapshot::Number(42)));

        let mut ubuf = [0u8; 7];
        assert_eq!(encode_utf_char(0x41, &mut ubuf), b"A");
        assert_eq!(encode_utf_char(0x3042, &mut ubuf), "あ".as_bytes());

        assert!(check_num(&num));
        assert!(check_str(&flt));
        assert!(dict_ref(&num).is_none());
        assert_eq!(dict_lock_val(&num), 2);
        assert_eq!(list_lock_val(&num), 2);
    }
}
