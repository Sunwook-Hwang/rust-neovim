//! Safe Rust boundary helpers over Neovim's `Value` (`typval_T`) union and C-owned containers.
//!
//! All `unsafe` union reads/writes and host error/allocation calls are isolated here so that
//! expression builtins (`f_abs`, `f_and`, `f_empty`, `f_len`, `f_range`, `f_srand`, etc.) and
//! internal evaluator kernels operate on safe `&Value`, `&mut Value`, and `&[Value]` slices.
use super::*;
use core::ffi::CStr;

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
    if v.kind == FLOAT {
        // SAFETY: `v.kind == FLOAT` guarantees `v.data.float` is the active union member.
        Some(unsafe { v.data.float })
    } else {
        None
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
    // SAFETY: `v` is a live `Value` reference on the editor main thread.
    unsafe { value_number(v, ptr::null_mut()) }
}

/// Converts `v` to `i64` using Vimscript's `tv_get_number_chk`, returning `(val, error)`.
#[inline]
pub(crate) fn get_number_checked(v: &Value) -> (i64, bool) {
    let mut error = false;
    // SAFETY: `v` is a live `Value` reference and `error` is a writable `bool`.
    let n = unsafe { value_number(v, &mut error) };
    (n, error)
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
    ret.kind = STRING;
    // SAFETY: `bytes` is a valid readable slice of length `bytes.len()`.
    ret.data.string = unsafe { duplicate(bytes.as_ptr(), bytes.len()) };
}

/// Safe Vimscript `empty(v)` predicate matching C's exact nullable/partial rules.
#[inline]
pub(crate) fn is_empty(v: &Value) -> bool {
    // SAFETY: Each match arm reads only the active union member for `v.kind`.
    unsafe {
        match v.kind {
            STRING | FUNC => v.data.string.is_null() || *v.data.string == 0,
            PARTIAL => false,
            NUMBER => v.data.number == 0,
            FLOAT => v.data.float == 0.0,
            LIST => list_len(v.data.list) == 0,
            DICT => v.data.dict.is_null() || (*v.data.dict).table.used == 0,
            BOOL => v.data.small != 1,
            SPECIAL => v.data.small == 0,
            BLOB => blob_len(v.data.blob) == 0,
            UNKNOWN => {
                emit_internal_error(c"f_empty(UNKNOWN)");
                true
            }
            _ => unreachable!(),
        }
    }
}

/// Safe Vimscript `len(v)` length query; returns `None` for invalid types (caller emits E701).
#[inline]
pub(crate) fn value_len(v: &Value) -> Option<i64> {
    // SAFETY: Each match arm reads only the active union member for `v.kind`.
    unsafe {
        match v.kind {
            NUMBER | STRING => {
                let mut buf = [0u8; 65];
                let s = value_string(v, buf.as_mut_ptr());
                let s = if s.is_null() {
                    crate::value::host::empty()
                } else {
                    s
                };
                Some(garray::string_len(s) as i64)
            }
            LIST => Some(i64::from(list_len(v.data.list))),
            BLOB => Some(i64::from(blob_len(v.data.blob))),
            DICT => Some(if v.data.dict.is_null() {
                0
            } else {
                (*v.data.dict).table.used as i64
            }),
            _ => None,
        }
    }
}

/// Safe Vimscript `non_zero_arg(v)` predicate.
#[inline]
pub(crate) fn is_non_zero(v: &Value) -> bool {
    // SAFETY: Each match arm reads only the active scalar union member for `v.kind`.
    unsafe {
        match v.kind {
            NUMBER => v.data.number != 0,
            BOOL => v.data.small == 1,
            STRING => !v.data.string.is_null() && *v.data.string != 0,
            _ => false,
        }
    }
}

/// Safe Vimscript `tv_check_num(v)` check (emits diagnostic on invalid type).
#[inline]
pub(crate) fn check_num(v: &Value) -> bool {
    if matches!(v.kind, NUMBER | BOOL | SPECIAL | STRING) {
        true
    } else {
        // SAFETY: `v.kind` is a valid `VarType` index into the static `num_errors` table.
        unsafe {
            (crate::value::typval_retired::reovim_value_message)(
                *crate::value::host::num_errors().add(v.kind as usize),
            );
        }
        false
    }
}

/// Safe Vimscript `tv_check_str(v)` check (emits diagnostic on invalid type).
#[inline]
pub(crate) fn check_str(v: &Value) -> bool {
    if matches!(v.kind, NUMBER | FLOAT | BOOL | SPECIAL | STRING) {
        true
    } else {
        // SAFETY: `v.kind` is a valid `VarType` index into the static `str_errors` table.
        unsafe {
            (crate::value::typval_retired::reovim_value_message)(
                *crate::value::host::str_errors().add(v.kind as usize),
            );
        }
        false
    }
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
    if dict_val.kind != DICT {
        return false;
    }
    // SAFETY: `dict_val.kind == DICT` guarantees `dict_val.data.dict` is active; `key_val` is live.
    unsafe {
        let d = dict_val.data.dict;
        if d.is_null() {
            return false;
        }
        let mut buf = [0u8; 65];
        let key = value_string(key_val, buf.as_mut_ptr());
        let key = if key.is_null() {
            crate::value::host::empty()
        } else {
            key
        };
        !dict_find(d, key, -1).is_null()
    }
}

/// Converts a `LIST` of integer codepoints into an owned UTF-8 `Vec<u8>`.
#[inline]
pub(crate) fn list_codepoints_to_bytes(list_val: &Value) -> Option<Vec<u8>> {
    if list_val.kind != LIST {
        return None;
    }
    // SAFETY: `list_val.kind == LIST` guarantees `list_val.data.list` is active.
    unsafe {
        let l = list_val.data.list;
        if l.is_null() {
            return Some(Vec::new());
        }
        let mut out = Vec::new();
        let mut item = first(l);
        while !item.is_null() {
            let mut error = false;
            let n = value_number(ptr::addr_of!((*item).value), &mut error) as i32;
            if (0..128).contains(&n) {
                out.push(n as u8);
            } else {
                let mut buf = [0u8; 7];
                out.extend_from_slice(encode_utf_char(n, &mut buf));
            }
            item = (*item).next;
        }
        Some(out)
    }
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
pub(crate) struct ListOut {
    list: *mut List,
}

impl ListOut {
    #[inline]
    pub(crate) fn alloc_ret(ret: &mut Value, capacity: isize) -> Self {
        // SAFETY: `ret` is a valid writable `Value` on the editor main thread.
        let list = unsafe { list_alloc_ret(ret, capacity) };
        Self { list }
    }

    #[inline]
    pub(crate) fn push_number(&mut self, n: i64) {
        // SAFETY: `self.list` was returned by `list_alloc_ret` and is live.
        unsafe {
            list_append_number(self.list, n);
        }
    }
}
