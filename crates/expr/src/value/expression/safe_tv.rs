//! Safe Rust boundary helpers over Neovim's `Value` (`typval_T`) union and C-owned containers.
//!
//! All `unsafe` union reads/writes and host error/allocation calls are isolated here so that
//! expression builtins (`f_abs`, `f_and`, `f_empty`, `f_len`, `f_range`, `f_srand`, etc.) and
//! internal evaluator kernels operate on safe `&Value`, `&mut Value`, and `&[Value]` slices.
use super::*;
use crate::value::expression::evaluator::{self, retired::hosts};
use crate::value::{
    OwnedPayload, ScalarSnapshot, ValueMut, ValueRef, ValueView,
    list_items::{Items, ListItems, Values},
};
use core::ffi::CStr;
use reovim_base::c_memory::CArray;
use reovim_features::safe_facade::{ListRef, TypvalMut, TypvalRef};
use std::rc::Rc;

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

/// `tv_get_float()`: a value that is no number reports its error and counts as `0.0`.
pub(crate) fn get_float(v: &Value) -> f64 {
    match v.view() {
        ValueView::Number(number) => number as f64,
        ValueView::Float(float) => float,
        ValueView::Unknown => {
            emit_internal_error(c"tv_get_float(UNKNOWN)");
            0.0
        }
        _ => {
            if let Some(error) = crate::value::float_conversion_error(v.kind) {
                emit_error(error);
            }
            0.0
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
    ret.set_number(n);
}

/// Writes a `FLOAT` result into `ret`.
#[inline]
pub(crate) fn set_float(ret: &mut Value, f: f64) {
    ret.put(crate::value::Value::float(f));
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
    let OwnedPayload::Text(Some(text)) = a.take_owned() else {
        return false;
    };
    let mut text = CArray::from(text);
    text.append_text(&[tail.to_bytes()]);
    a.put(text.into_text().into());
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
    from.clone_into(to);
}

/// Safe equality check over two borrowed `Value`s (`tv_equal`).
#[inline]
pub(crate) fn values_equal(a: &Value, b: &Value, ic: bool) -> bool {
    a.equals(b, ic)
}

/// Safe wrapper around `eval_expr_ext` for 2-argument callbacks.
#[inline]
pub(crate) fn eval_expr(
    expr: &mut Value,
    is_reduce: bool,
    argv: &mut [Value; 3],
    ret: &mut Value,
) -> bool {
    evaluator::eval_expr_value(expr, is_reduce, argv, 2, ret)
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
            FUNC => v.as_text().is_none_or(CStr::is_empty),
            PARTIAL => false,
            LIST => list_ref(v).is_none_or(|l| l.is_empty()),
            DICT => dict_ref(v).is_none_or(|d| d.is_empty()),
            BLOB => v.blob_bytes().is_empty(),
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
        LIST => Some(list_ref(v).map_or(0, |l| i64::from(l.len()))),
        BLOB => Some(v.blob_bytes().len() as i64),
        DICT => Some(dict_ref(v).map_or(0, |d| d.len() as i64)),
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
pub(crate) fn deep_copy_into(src: &Value, dst: &mut Value, ref_copy: bool, use_copy_id: bool) {
    let id = if use_copy_id {
        crate::value::expression::evaluator::next_copy_id()
    } else {
        0
    };
    let copy = crate::value::copy::Copying::new(None, ref_copy, id).value(src);
    *dst = copy.unwrap_or(Value::empty(src.kind));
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
pub(crate) fn emit_string_error(fmt: &CStr, arg: impl AsRef<CStr>) {
    string_error(fmt, arg.as_ref());
}

fn string_error(fmt: &CStr, arg: &CStr) {
    let mut buf = [0u8; 1025];
    let formatted = format_error_cstr(&mut buf, fmt.to_bytes(), ErrorArg::String(arg.to_bytes()));
    crate::message::emsg_cstr(formatted);
}

/// Returns `true` iff `dict_val` is a non-null `DICT` containing `key_val` (converted as string).
#[inline]
pub(crate) fn dict_has_key(dict_val: &Value, key_val: &Value) -> bool {
    let Some(d) = dict_ref(dict_val) else {
        return false;
    };
    let mut buf = [0u8; 65];
    let key = get_string_buf(key_val, &mut buf).unwrap_or(c"");
    d.contains_key(key.to_bytes())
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

/// Converts `v` to a NUL-terminated [`ValueText`] via `tv_get_string` (never fails, returns `c""` on error).
#[inline]
pub(crate) fn get_string(v: &Value) -> crate::value::control::ValueText<'_> {
    crate::value::control::value_text(v)
}

/// Converts `v` to a NUL-terminated [`ValueText`] via `tv_get_string_chk`, returning `None` on type error.
#[inline]
pub(crate) fn get_string_checked(v: &Value) -> Option<crate::value::control::ValueText<'_>> {
    crate::value::control::value_text_checked(v)
}

/// Converts `v` to a `&CStr` using caller-supplied `buf` for numeric conversions; `None` on error.
#[inline]
pub(crate) fn get_string_buf<'a>(v: &'a Value, buf: &'a mut [u8; 65]) -> Option<&'a CStr> {
    v.text(buf)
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
    list: Option<&'a OwnedList>,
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

/// `v:key` and `v:val` while a `filter()` or the like sets them. They get back what they had, and
/// `did_emsg` too, when it ends.
pub(crate) struct KeyVal {
    vim: OwnedDict,
    key: usize,
    val: usize,
    saved_val: Value,
    saved_key: Value,
    saved_error: i32,
}

impl KeyVal {
    #[inline]
    pub(crate) fn enter() -> Self {
        let saved_val = evaluator::prepare_vim_variable(hosts::VV_VAL);
        let saved_key = evaluator::prepare_vim_variable(hosts::VV_KEY);
        let vim = evaluator::eval_host::vim_scope();
        Self {
            key: evaluator::vars::retired::vim_place(hosts::VV_KEY),
            val: evaluator::vars::retired::vim_place(hosts::VV_VAL),
            vim,
            saved_val,
            saved_key,
            saved_error: reovim_base::editor_globals::take_did_emsg(),
        }
    }

    /// Runs `f`, which runs no script code, on `v:key`.
    #[inline(always)]
    pub(crate) fn with_key<R>(&mut self, f: impl FnOnce(&mut Value) -> R) -> R {
        self.with(self.key, hosts::VV_KEY, f)
    }

    /// Runs `f`, which runs no script code, on `v:val`.
    #[inline(always)]
    pub(crate) fn with_val<R>(&mut self, f: impl FnOnce(&mut Value) -> R) -> R {
        self.with(self.val, hosts::VV_VAL, f)
    }

    #[inline(always)]
    fn with<R>(&mut self, at: usize, index: i32, f: impl FnOnce(&mut Value) -> R) -> R {
        let mut items = self.vim.change();
        if let Some(item) = items.item_at_mut(at) {
            return f(&mut item.value);
        }
        drop(items);
        Self::with_parked(index, f)
    }

    /// [`Self::with`] for a variable that `v:` does not have.
    #[cold]
    #[inline(never)]
    fn with_parked<R>(index: i32, f: impl FnOnce(&mut Value) -> R) -> R {
        evaluator::vars::with_vim_value_mut(index, f).expect("a known index")
    }

    #[inline]
    pub(crate) fn set_key_number(&mut self, number: i64) {
        self.with_key(|slot| slot.set_number(number));
    }
}

impl Drop for KeyVal {
    #[inline]
    fn drop(&mut self) {
        evaluator::restore_vim_variable(hosts::VV_KEY, core::mem::take(&mut self.saved_key));
        evaluator::restore_vim_variable(hosts::VV_VAL, core::mem::take(&mut self.saved_val));
        reovim_base::editor_globals::set_did_emsg(
            reovim_base::editor_globals::did_emsg() | self.saved_error,
        );
    }
}

/// Runs `f` on the Blob of `v`, unless that is null.
#[inline]
pub(crate) fn with_blob<R>(v: &Value, f: impl FnOnce(&Blob) -> R) -> Option<R> {
    v.as_blob().map(|blob| f(blob))
}

/// Inserts `item` into `list_val` before `before` (or at the end when `None`).
#[inline]
pub(crate) fn list_insert_at(list_val: &Value, item: &Value, before: Option<i64>) -> bool {
    let Some(list) = list_ref(list_val) else {
        return false;
    };
    let at = match before {
        Some(pos) if pos != i64::from(list.len()) => list.items.position(i64::from(pos as i32)),
        _ => Some(list.items.len()),
    };
    let Some(at) = at else {
        return false;
    };
    list.items.insert(at, item.duplicate());
    true
}

/// The list of a `LIST` `Value` that is not null.
#[inline]
pub(crate) fn list_ref(v: &Value) -> Option<&OwnedList> {
    v.as_list()
}

/// Runs `f` on the values of a list, unless `v` is no list or a null one. `f` runs no script.
#[inline]
pub(crate) fn with_list_items<R>(v: &Value, f: impl FnOnce(&ListItems) -> R) -> Option<R> {
    v.as_list().map(|list| f(&list.items))
}

/// The values that a list has now, for a walk that may show a message or run script code. A value that is
/// no list, or a null list, has none.
#[inline]
pub(crate) fn list_values(v: &Value) -> Rc<Values> {
    v.list_values()
}

/// Reads the values of a list from item `idx` on; `read` runs no script and shows no message. `None` when
/// a list with items has no such item.
#[inline]
pub(crate) fn list_values_from<R>(
    v: &Value,
    idx: i32,
    read: impl FnOnce(Items<'_>) -> R,
) -> Option<R> {
    let values = list_ref(v).map(|list| list.look());
    let Some(values) = values.filter(|values| !values.is_empty()) else {
        return Some(read(Items::default()));
    };
    let at = values.position(i64::from(idx))?;
    Some(read(values.iter_from(at)))
}

/// Returns the lock level of a `LIST` `Value` (`2` when null).
#[inline]
pub(crate) fn list_lock_val(v: &Value) -> i32 {
    list_ref(v).map_or(2, |l| l.lock.get())
}

/// The dictionary of a `DICT` `Value` that is not null.
#[inline]
pub(crate) fn dict_ref(v: &Value) -> Option<&OwnedDict> {
    v.as_dict()
}

/// Runs `f` on a dictionary, unless `v` is no dictionary or a null one. `f` runs no script.
#[inline]
pub(crate) fn with_dict<R>(v: &Value, f: impl FnOnce(&OwnedDict) -> R) -> Option<R> {
    v.as_dict().map(f)
}

/// Returns the lock level of a `DICT` `Value` (`2` when null).
#[inline]
pub(crate) fn dict_lock_val(v: &Value) -> i32 {
    dict_ref(v).map_or(2, |d| d.lock.get())
}

/// Visits the entries that a dictionary has now; `visit` may run anything.
#[inline]
pub(crate) fn for_each_dict(v: &Value, mut visit: impl FnMut(&CStr, &Value) -> bool) {
    let Some(d) = dict_ref(v) else {
        return;
    };
    for (item, _) in d.read().items() {
        if !visit(item.name(), &item.value) {
            break;
        }
    }
}

/// Adds a string entry (`key -> val`) to a live mutable Vimscript dictionary.
#[inline]
pub(crate) fn dict_add_bytes(dict: &OwnedDict, key: &[u8], val: &[u8]) {
    let clamped = val.split(|&b| b == 0).next().unwrap_or(val);
    let _ = dict.add_bytes(key, clamped);
}

/// Adds a NUL-terminated C string entry (`key -> val`) to a live mutable Vimscript dictionary.
#[inline]
pub(crate) fn dict_add_cstr(dict: &OwnedDict, key: &[u8], val: &CStr) {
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
