//! Lvalue traversal keeps recursive parsing and container lookup in Rust.
use super::retired::hosts;
use super::*;
use crate::allocation::xmemdupz;
use reovim_features::safe_facade::TypvalRef;

pub type LValueHost = u8;

const VV_LUA_INDEX: i32 = 101;
const GLV_QUIET: i32 = 2;
const GLV_NO_AUTOLOAD: i32 = 4;
const GLV_READ_ONLY: i32 = 16;

/// Outcome of resolving a dictionary key in an lvalue chain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DictLookupStatus {
    Error,
    Resolved,
    NewKey,
}

/// Parameters for dictionary key lookup in an lvalue subscript chain.
struct DictLookup<'a> {
    name: *mut u8,
    key: *mut u8,
    length: i32,
    end: &'a mut *mut u8,
    first: *mut Value,
    flags: i32,
    unlet: bool,
    result: *mut Value,
}

/// RAII wrapper around an owned `Value` that clears its payload on drop.
pub(super) struct OwnedValue(Value);

impl OwnedValue {
    #[inline]
    pub(super) const fn empty() -> Self {
        Self(userfunc::empty_value())
    }

    #[inline]
    pub(super) fn as_ptr(&self) -> *const Value {
        &self.0
    }

    #[inline]
    pub(super) fn as_mut_ptr(&mut self) -> *mut Value {
        &mut self.0
    }

    #[inline]
    pub(super) fn reset(&mut self) {
        *self = Self::empty();
    }
}

impl Drop for OwnedValue {
    fn drop(&mut self) {
        // SAFETY: `self.0` is an initialized `Value` owned by this guard.
        unsafe {
            crate::value::typval_retired::entry_tv_clear(&mut self.0);
        }
    }
}

/// RAII wrapper around `LValue` that frees `expanded` and `key` on drop.
pub(super) struct OwnedLValue(LValue);

impl OwnedLValue {
    #[inline]
    pub(super) fn new() -> Self {
        Self(LValue::default())
    }

    #[inline]
    pub(super) fn as_ref(&self) -> &LValue {
        &self.0
    }

    #[inline]
    pub(super) fn as_mut_ptr(&mut self) -> *mut LValue {
        &mut self.0
    }
}

impl Drop for OwnedLValue {
    fn drop(&mut self) {
        // SAFETY: `self.0` is an initialized `LValue` whose heap fields are owned by this guard.
        unsafe {
            clear_lval(&mut self.0);
        }
    }
}

#[inline]
fn is_lua_partial_ref(tv: TypvalRef<'_>, lua_partial: *const Partial) -> bool {
    tv.as_partial_ptr()
        .is_some_and(|p| core::ptr::eq(p.cast::<Partial>(), lua_partial))
}

/// Returns `true` when `first`/`second` begin an lvalue subscript (`[...]` or `.key`, not `.=`/`..`).
#[inline]
fn is_subscript_start(first: u8, second: u8) -> bool {
    first == b'[' || (first == b'.' && !matches!(second, b'=' | b'.'))
}

/// Returns the length of the leading ASCII identifier (`[A-Za-z0-9_]*`) after `.`.
#[inline]
fn scan_dot_key_len(bytes: &[u8]) -> usize {
    bytes
        .iter()
        .take_while(|&&b| b.is_ascii_alphanumeric() || b == b'_')
        .count()
}

/// Validates a numeric byte assignment into a Blob (`0..=255`).
#[inline]
fn blob_byte_from_number(number: i64) -> Option<u8> {
    u8::try_from(number).ok()
}

/// Returns `true` when `byte` is a valid delimiter immediately following an expanded `:unlet` name.
#[inline]
fn is_valid_unlet_tail(byte: u8) -> bool {
    matches!(byte, b' ' | b'\t' | b'[' | b'.')
}

/// Returns `true` when a compound assignment operator (not `=`) is active.
#[inline]
fn is_compound_op(op_byte: Option<u8>) -> bool {
    op_byte.is_some_and(|b| b != b'=')
}

unsafe fn get_lval_dict_item(lp: *mut LValue, args: DictLookup<'_>) -> DictLookupStatus {
    // SAFETY: Caller guarantees `lp`, `args.name`, `args.key`/`args.first`, and `args.end` satisfy the lvalue ABI.
    unsafe {
        let p = *args.end;
        let mut buffer = [0u8; 65];
        let key = if args.length == -1 {
            crate::value::reovim_tv_get_string_buf_chk(args.first, buffer.as_mut_ptr()).cast_mut()
        } else {
            args.key
        };
        (*lp).list = ptr::null_mut();
        if (*(*lp).tv).data.dict.is_null() {
            let dict = crate::value::reovim_tv_dict_alloc();
            (*(*lp).tv).data.dict = dict;
            (*dict).refs += 1;
        }
        (*lp).dict = (*(*lp).tv).data.dict;
        (*lp).dict_item = crate::value::reovim_tv_dict_find((*lp).dict, key, args.length as isize);
        if !args.result.is_null() && (*(*lp).dict).scope != 0 {
            let saved = if args.length != -1 {
                let byte = *key.add(args.length as usize);
                *key.add(args.length as usize) = 0;
                byte
            } else {
                0
            };
            let wrong = ((*(*lp).dict).scope == 2
                && matches!((*args.result).kind, FUNC | PARTIAL)
                && reovim_var_wrong_func_name(key, (*lp).dict_item.is_null()))
                || !reovim_valid_varname(key);
            if args.length != -1 {
                *key.add(args.length as usize) = saved;
            }
            if wrong {
                return DictLookupStatus::Error;
            }
        }
        if !(*lp).dict_item.is_null()
            && is_lua_partial_ref(
                TypvalRef::from_ref(&(*(*lp).dict_item).value),
                super::vars::reovim_vars_get_partial(VV_LUA_INDEX),
            )
            && args.length == -1
            && args.result.is_null()
        {
            hosts::reovim_lvalue_diagnostic(12, c"v:['lua']".as_ptr().cast(), 0);
            return DictLookupStatus::Error;
        }
        if (*lp).dict_item.is_null() {
            if (*lp).dict == hosts::get_vimvar_dict()
                || ptr::addr_of_mut!((*(*lp).dict).table)
                    == userfunc::reovim_user_get_funccal_args_ht()
            {
                hosts::reovim_lvalue_diagnostic(0, args.name, 0);
                return DictLookupStatus::Error;
            }
            if matches!(*p, b'[' | b'.') || args.unlet {
                if args.flags & GLV_QUIET == 0 {
                    hosts::reovim_lvalue_diagnostic(1, key, 0);
                }
                return DictLookupStatus::Error;
            }
            let key_len = if args.length == -1 {
                garray::string_len(key)
            } else {
                args.length as usize
            };
            (*lp).key = xmemdupz(key.cast(), key_len);
            *args.end = p;
            return DictLookupStatus::NewKey;
        }
        if args.flags & GLV_READ_ONLY == 0
            && (reovim_var_check_ro(
                i32::from((*(*lp).dict_item).flags),
                args.name,
                p.offset_from(args.name) as usize,
            ) || reovim_var_check_lock(
                i32::from((*(*lp).dict_item).flags),
                args.name,
                p.offset_from(args.name) as usize,
            ))
        {
            return DictLookupStatus::Error;
        }
        (*lp).tv = ptr::addr_of_mut!((*(*lp).dict_item).value);
        DictLookupStatus::Resolved
    }
}

unsafe fn get_lval_blob(
    lp: *mut LValue,
    first: *mut Value,
    last: *mut Value,
    empty: bool,
    quiet: bool,
) -> bool {
    // SAFETY: Caller guarantees `lp` points to a Blob `Value` and `first`/`last` are valid `Value` pointers.
    unsafe {
        let blob = (*(*lp).tv).data.blob;
        let len = if blob.is_null() { 0 } else { (*blob).array.len };
        (*lp).first = if empty {
            0
        } else {
            crate::value::reovim_tv_get_number_chk(first, ptr::null_mut()) as i32
        };
        if crate::value::reovim_tv_blob_check_index(len, i64::from((*lp).first), quiet) == 0 {
            return false;
        }
        if (*lp).range && !(*lp).empty_end {
            (*lp).last = crate::value::reovim_tv_get_number_chk(last, ptr::null_mut()) as i32;
            if crate::value::reovim_tv_blob_check_range(
                len,
                i64::from((*lp).first),
                i64::from((*lp).last),
                quiet,
            ) == 0
            {
                return false;
            }
        }
        (*lp).blob = (*(*lp).tv).data.blob;
        (*lp).tv = ptr::null_mut();
        true
    }
}

unsafe fn get_lval_list(
    lp: *mut LValue,
    first: *mut Value,
    last: *mut Value,
    empty: bool,
    quiet: bool,
) -> bool {
    // SAFETY: Caller guarantees `lp` points to a List `Value` and `first`/`last` are valid `Value` pointers.
    unsafe {
        (*lp).first = if empty {
            0
        } else {
            crate::value::reovim_tv_get_number_chk(first, ptr::null_mut()) as i32
        };
        (*lp).dict = ptr::null_mut();
        (*lp).list = (*(*lp).tv).data.list;
        (*lp).item = crate::value::reovim_tv_list_check_range_index_one(
            (*lp).list,
            ptr::addr_of_mut!((*lp).first),
            quiet,
        );
        if (*lp).item.is_null() {
            return false;
        }
        if (*lp).range && !(*lp).empty_end {
            (*lp).last = crate::value::reovim_tv_get_number_chk(last, ptr::null_mut()) as i32;
            if crate::value::reovim_tv_list_check_range_index_two(
                (*lp).list,
                ptr::addr_of_mut!((*lp).first),
                (*lp).item,
                ptr::addr_of_mut!((*lp).last),
                quiet,
            ) == 0
            {
                return false;
            }
        }
        (*lp).tv = ptr::addr_of_mut!((*(*lp).item).value);
        true
    }
}

unsafe fn get_lval_subscript(
    lp: *mut LValue,
    mut cursor: *mut u8,
    name: *mut u8,
    result: *mut Value,
    unlet: bool,
    flags: i32,
) -> *mut u8 {
    // SAFETY: Caller guarantees `lp`, `cursor`, `name`, and optional `result` are valid lvalue pointers.
    unsafe {
        let quiet = flags & GLV_QUIET != 0;
        let mut first = OwnedValue::empty();
        let mut last = OwnedValue::empty();
        let mut empty = false;
        while *cursor != 0 && is_subscript_start(*cursor, *cursor.add(1)) {
            if *cursor == b'.' && (*(*lp).tv).kind != DICT {
                if !quiet {
                    hosts::reovim_lvalue_diagnostic(2, name, 0);
                }
                return ptr::null_mut();
            }
            if !matches!((*(*lp).tv).kind, LIST | DICT | BLOB) {
                if !quiet {
                    hosts::reovim_lvalue_diagnostic(3, name, 0);
                }
                return ptr::null_mut();
            }
            if (*(*lp).tv).kind == LIST && (*(*lp).tv).data.list.is_null() {
                crate::value::reovim_tv_list_alloc_ret((*lp).tv, -1);
            } else if (*(*lp).tv).kind == BLOB && (*(*lp).tv).data.blob.is_null() {
                crate::value::reovim_tv_blob_alloc_ret((*lp).tv);
            }
            if (*lp).range {
                if !quiet {
                    hosts::reovim_lvalue_diagnostic(4, name, 0);
                }
                return ptr::null_mut();
            }
            let mut length = -1_i32;
            let mut key = ptr::null_mut();
            if *cursor == b'.' {
                key = cursor.add(1);
                let tail = core::ffi::CStr::from_ptr(key.cast()).to_bytes();
                let ident_len = scan_dot_key_len(tail);
                if ident_len == 0 {
                    if !quiet {
                        hosts::reovim_lvalue_diagnostic(5, name, 0);
                    }
                    return ptr::null_mut();
                }
                length = ident_len as i32;
                cursor = key.add(ident_len);
            } else {
                cursor = crate::text::reovim_text_skipwhite(cursor.add(1));
                if *cursor == b':' {
                    empty = true;
                } else {
                    empty = false;
                    let mut context = EvalArg::parsing();
                    context.flags = 1;
                    if reovim_eval1(&mut cursor, first.as_mut_ptr(), &mut context) == 0
                        || !crate::value::expression::reovim_tv_check_str(first.as_mut_ptr())
                    {
                        return ptr::null_mut();
                    }
                    cursor = crate::text::reovim_text_skipwhite(cursor);
                }
                if *cursor == b':' {
                    if (*(*lp).tv).kind == DICT {
                        if !quiet {
                            hosts::reovim_lvalue_diagnostic(6, name, 0);
                        }
                        return ptr::null_mut();
                    }
                    if !result.is_null()
                        && !(((*result).kind == LIST && !(*result).data.list.is_null())
                            || ((*result).kind == BLOB && !(*result).data.blob.is_null()))
                    {
                        if !quiet {
                            hosts::reovim_lvalue_diagnostic(7, name, 0);
                        }
                        return ptr::null_mut();
                    }
                    cursor = crate::text::reovim_text_skipwhite(cursor.add(1));
                    if *cursor == b']' {
                        (*lp).empty_end = true;
                    } else {
                        (*lp).empty_end = false;
                        let mut context = EvalArg::parsing();
                        context.flags = 1;
                        if reovim_eval1(&mut cursor, last.as_mut_ptr(), &mut context) == 0
                            || !crate::value::expression::reovim_tv_check_str(last.as_mut_ptr())
                        {
                            return ptr::null_mut();
                        }
                    }
                    (*lp).range = true;
                } else {
                    (*lp).range = false;
                }
                if *cursor != b']' {
                    if !quiet {
                        hosts::reovim_lvalue_diagnostic(8, name, 0);
                    }
                    return ptr::null_mut();
                }
                cursor = cursor.add(1);
            }
            if (*(*lp).tv).kind == DICT {
                match get_lval_dict_item(
                    lp,
                    DictLookup {
                        name,
                        key,
                        length,
                        end: &mut cursor,
                        first: first.as_mut_ptr(),
                        flags,
                        unlet,
                        result,
                    },
                ) {
                    DictLookupStatus::Error => return ptr::null_mut(),
                    DictLookupStatus::NewKey => break,
                    DictLookupStatus::Resolved => {}
                }
            } else if (*(*lp).tv).kind == BLOB {
                if !get_lval_blob(lp, first.as_mut_ptr(), last.as_mut_ptr(), empty, quiet) {
                    return ptr::null_mut();
                }
                break;
            } else if !get_lval_list(lp, first.as_mut_ptr(), last.as_mut_ptr(), empty, quiet) {
                return ptr::null_mut();
            }
            first.reset();
            last.reset();
        }
        cursor
    }
}

pub(super) unsafe fn get_lval(
    name: *mut u8,
    result: *mut Value,
    lp: *mut LValue,
    unlet: bool,
    skip: bool,
    flags: i32,
    name_flags: i32,
) -> *mut u8 {
    // SAFETY: Caller guarantees `name`, `lp`, and optional `result` satisfy the lvalue ABI contract.
    unsafe {
        *lp = LValue::default();
        if skip {
            (*lp).name = name;
            return reovim_find_name_end(name, ptr::null_mut(), ptr::null_mut(), 1 | name_flags)
                .cast_mut();
        }
        let mut start = ptr::null();
        let mut end = ptr::null();
        let mut cursor = reovim_find_name_end(name, &mut start, &mut end, name_flags).cast_mut();
        if !start.is_null() {
            if unlet
                && !is_valid_unlet_tail(*cursor)
                && !super::eval_host::ends_command(i32::from(*cursor))
            {
                hosts::reovim_lvalue_diagnostic(9, cursor, 0);
                return ptr::null_mut();
            }
            (*lp).expanded =
                reovim_make_expanded_name(name, start.cast_mut(), end.cast_mut(), cursor);
            (*lp).name = (*lp).expanded;
            if (*lp).expanded.is_null() {
                if !crate::value::expression::evaluator::vars::retired::reovim_evaluator_aborting()
                    && flags & GLV_QUIET == 0
                {
                    reovim_base::editor_globals::set_emsg_severe(1);
                    hosts::reovim_lvalue_diagnostic(10, name, 0);
                    return ptr::null_mut();
                }
                (*lp).len = 0;
            } else {
                (*lp).len = garray::string_len((*lp).name);
            }
        } else {
            (*lp).name = name;
            (*lp).len = cursor.offset_from(name) as usize;
        }
        if !matches!(*cursor, b'[' | b'.') || (*lp).name.is_null() {
            return cursor;
        }
        let mut table = ptr::null_mut();
        let item = reovim_find_var(
            (*lp).name,
            (*lp).len,
            if flags & GLV_READ_ONLY != 0 {
                ptr::null_mut()
            } else {
                &mut table
            },
            flags & GLV_NO_AUTOLOAD,
        );
        if item.is_null() {
            if flags & GLV_QUIET == 0 {
                hosts::reovim_lvalue_diagnostic(11, (*lp).name, (*lp).len as i32);
            }
            return ptr::null_mut();
        }
        (*lp).tv = ptr::addr_of_mut!((*item).value);
        if (*(*lp).tv).kind == PARTIAL
            && (*(*lp).tv).data.pointer.cast::<Partial>()
                == super::vars::reovim_vars_get_partial(VV_LUA_INDEX)
        {
            return cursor;
        }
        cursor = get_lval_subscript(lp, cursor, name, result, unlet, flags);
        if cursor.is_null() {
            return ptr::null_mut();
        }
        // Expanded names use another allocation; native metadata stores the wrapping address difference.
        (*lp).len = (cursor as usize).wrapping_sub((*lp).name as usize);
        cursor
    }
}

pub(super) unsafe fn clear_lval(lp: *mut LValue) {
    // SAFETY: Caller guarantees `lp` points to an initialized `LValue` whose heap allocations can be freed.
    unsafe {
        crate::allocation::xfree((*lp).expanded.cast());
        crate::allocation::xfree((*lp).key.cast());
        (*lp).expanded = ptr::null_mut();
        (*lp).key = ptr::null_mut();
    }
}

pub(super) unsafe fn set_var_lval(
    lp: *mut LValue,
    end: *mut u8,
    result: *mut Value,
    copy: bool,
    constant: bool,
    op: *const u8,
) {
    // SAFETY: Caller guarantees `lp`, `end`, `result`, and optional `op` satisfy the lvalue assignment ABI.
    unsafe {
        let op_byte = (!op.is_null()).then(|| *op);
        if (*lp).tv.is_null() {
            let saved = *end;
            *end = 0;
            if !(*lp).blob.is_null() {
                if is_compound_op(op_byte) {
                    hosts::reovim_lvalue_diagnostic(13, op, 0);
                    *end = saved;
                    return;
                }
                if (crate::value::typval_retired::reovim_value_lock)(
                    (*(*lp).blob).lock,
                    (*lp).name,
                    crate::value::TV_CSTRING,
                ) {
                    *end = saved;
                    return;
                }
                if (*lp).range && (*result).kind == BLOB {
                    if (*lp).empty_end {
                        (*lp).last = (*(*lp).blob).array.len - 1;
                    }
                    if crate::value::reovim_tv_blob_set_range(
                        (*lp).blob,
                        i64::from((*lp).first),
                        i64::from((*lp).last),
                        result,
                    ) == 0
                    {
                        *end = saved;
                        return;
                    }
                } else {
                    let mut error = false;
                    let number = crate::value::reovim_tv_get_number_chk(result, &mut error);
                    if !error {
                        if let Some(byte) = blob_byte_from_number(number) {
                            crate::value::reovim_tv_blob_set_append((*lp).blob, (*lp).first, byte);
                        } else {
                            hosts::reovim_lvalue_invalid_blob(number);
                        }
                    }
                }
            } else if is_compound_op(op_byte) {
                if constant {
                    hosts::reovim_lvalue_diagnostic(14, (*lp).name, 0);
                    *end = saved;
                    return;
                }
                let mut item = ptr::null_mut();
                let mut value = OwnedValue::empty();
                if reovim_eval_variable(
                    (*lp).name,
                    (*lp).len as i32,
                    value.as_mut_ptr(),
                    &mut item,
                    true,
                    false,
                ) == 1
                    && (item.is_null()
                        || (!reovim_var_check_ro(
                            i32::from((*item).flags),
                            (*lp).name,
                            crate::value::TV_CSTRING,
                        ) && !crate::value::expression::reovim_tv_check_lock(
                            ptr::addr_of!((*item).value),
                            (*lp).name,
                            crate::value::TV_CSTRING,
                        )))
                    && (crate::value::expression::executor::entry_eexe_mod_op)(
                        value.as_mut_ptr(),
                        result,
                        op,
                    ) == 1
                {
                    super::eval_host::set_var((*lp).name, (*lp).len, value.as_mut_ptr(), false);
                }
            } else {
                hosts::set_var_const((*lp).name, (*lp).len, result, copy, constant);
            }
            *end = saved;
            return;
        }
        let lock = if (*lp).key.is_null() {
            (*(*lp).tv).lock
        } else {
            (*(*(*lp).tv).data.dict).lock
        };
        if (crate::value::typval_retired::reovim_value_lock)(
            lock,
            (*lp).name,
            crate::value::TV_CSTRING,
        ) {
            return;
        }
        if (*lp).range {
            if constant {
                hosts::reovim_lvalue_diagnostic(15, (*lp).name, 0);
                return;
            }
            crate::value::reovim_tv_list_assign_range(
                (*lp).list,
                (*result).data.list,
                (*lp).first,
                (*lp).last,
                (*lp).empty_end,
                op,
                (*lp).name,
            );
            return;
        }
        let dict = (*lp).dict;
        let watched =
            !dict.is_null() && (*dict).watchers.next != ptr::addr_of_mut!((*dict).watchers);
        let mut old = OwnedValue::empty();
        if constant {
            hosts::reovim_lvalue_diagnostic(16, (*lp).name, 0);
            return;
        }
        let mut modify = false;
        if !(*lp).key.is_null() {
            if is_compound_op(op_byte) {
                hosts::reovim_lvalue_diagnostic(1, (*lp).key, 0);
                return;
            }
            let target = (*(*lp).tv).data.dict;
            if (target == super::eval_host::global_dict()
                || ptr::addr_of_mut!((*target).table)
                    == userfunc::reovim_user_get_funccal_local_ht())
                && matches!((*result).kind, FUNC | PARTIAL)
                && reovim_var_wrong_func_name((*lp).key, true)
            {
                return;
            }
            let item = crate::value::reovim_tv_dict_item_alloc_len(
                (*lp).key,
                garray::string_len((*lp).key),
            );
            if crate::value::reovim_tv_dict_add(target, item) == 0 {
                crate::allocation::xfree(item.cast());
                return;
            }
            (*lp).tv = ptr::addr_of_mut!((*item).value);
        } else {
            if watched {
                crate::value::reovim_tv_copy((*lp).tv, old.as_mut_ptr());
            }
            if is_compound_op(op_byte) {
                (crate::value::expression::executor::entry_eexe_mod_op)((*lp).tv, result, op);
                modify = true;
            } else {
                crate::value::typval_retired::entry_tv_clear((*lp).tv);
            }
        }
        if !modify {
            if copy {
                crate::value::reovim_tv_copy(result, (*lp).tv);
            } else {
                ptr::copy(result, (*lp).tv, 1);
                (*(*lp).tv).lock = 0;
                *result = userfunc::empty_value();
            }
        }
        if watched {
            if (*old.as_ptr()).kind == UNKNOWN {
                crate::value::expression::reovim_tv_dict_watcher_notify(
                    dict,
                    (*lp).key,
                    (*lp).tv,
                    ptr::null_mut(),
                );
            } else {
                crate::value::expression::reovim_tv_dict_watcher_notify(
                    dict,
                    ptr::addr_of!((*(*lp).dict_item).key).cast(),
                    (*lp).tv,
                    old.as_mut_ptr(),
                );
            }
        }
    }
}

macro_rules! lvalue_abi {
    ($symbol:ident => $inner:ident ($($arg:ident: $ty:ty),*) -> $ret:ty) => {
        /// # Safety
        /// Native arguments and host services satisfy the pinned lvalue contract.
        pub unsafe extern "C" fn $symbol(_host: *const LValueHost, $($arg: $ty),*) -> $ret {
            // SAFETY: Caller upholds the native lvalue ABI contract.
            unsafe { $inner($($arg),*) }
        }
    };
}

lvalue_abi!(reovim_lvalue_get => get_lval(
    name: *mut u8,
    result: *mut Value,
    lp: *mut LValue,
    unlet: bool,
    skip: bool,
    flags: i32,
    name_flags: i32
) -> *mut u8);

lvalue_abi!(reovim_lvalue_clear => clear_lval(lp: *mut LValue) -> ());

lvalue_abi!(reovim_lvalue_set => set_var_lval(
    lp: *mut LValue,
    end: *mut u8,
    result: *mut Value,
    copy: bool,
    constant: bool,
    op: *const u8
) -> ());

/// # Safety
/// Native arguments and host services satisfy the pinned lvalue contract.
pub unsafe extern "C" fn reovim_f_islocked(
    _host: *const LValueHost,
    args: *mut Value,
    ret: *mut Value,
) {
    // SAFETY: Caller guarantees `args` and `ret` are valid Vimscript builtin `Value` pointers.
    unsafe {
        (*ret).data.number = -1;
        let mut buffer = [0u8; 65];
        let p = crate::value::reovim_tv_get_string_buf_chk(args, buffer.as_mut_ptr());
        let name = if p.is_null() {
            crate::value::host::empty().cast_mut()
        } else {
            p.cast_mut()
        };
        let mut lv = OwnedLValue::new();
        let end = get_lval(
            name,
            ptr::null_mut(),
            lv.as_mut_ptr(),
            false,
            false,
            GLV_NO_AUTOLOAD | GLV_READ_ONLY,
            2,
        );
        let state = lv.as_ref();
        if !end.is_null() && !state.name.is_null() {
            if *end != 0 {
                let fmt = if state.len == 0 {
                    c"E475: Invalid argument: %s"
                } else {
                    c"E488: Trailing characters: %s"
                };
                (crate::value::typval_retired::reovim_value_string_error)(fmt.as_ptr().cast(), end);
            } else if state.tv.is_null() {
                let di = reovim_find_var(state.name, state.len, ptr::null_mut(), 1);
                if !di.is_null() {
                    (*ret).data.number = i64::from(
                        (*di).flags & 8 != 0
                            || crate::value::reovim_tv_islocked(ptr::addr_of!((*di).value)),
                    );
                }
            } else if state.range {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E786: Range not allowed".as_ptr().cast(),
                );
            } else if !state.key.is_null() {
                (crate::value::typval_retired::reovim_value_string_error)(
                    c"E716: Key not present in Dictionary: \"%s\""
                        .as_ptr()
                        .cast(),
                    state.key,
                );
            } else if !state.list.is_null() {
                (*ret).data.number = i64::from(crate::value::reovim_tv_islocked(ptr::addr_of!(
                    (*state.item).value
                )));
            } else {
                (*ret).data.number = i64::from(crate::value::reovim_tv_islocked(ptr::addr_of!(
                    (*state.dict_item).value
                )));
            }
        }
    }
}

#[cfg(test)]
mod lvalue_safe_tests {
    use super::{
        blob_byte_from_number, is_compound_op, is_subscript_start, is_valid_unlet_tail,
        scan_dot_key_len,
    };

    #[test]
    fn subscript_and_dot_key_helpers_match_vimscript_rules() {
        assert!(is_subscript_start(b'[', b'0'));
        assert!(is_subscript_start(b'.', b'a'));
        assert!(!is_subscript_start(b'.', b'='));
        assert!(!is_subscript_start(b'.', b'.'));
        assert!(!is_subscript_start(b' ', b'a'));

        assert_eq!(scan_dot_key_len(b"foo_123.bar"), 7);
        assert_eq!(scan_dot_key_len(b"foo-bar"), 3);
        assert_eq!(scan_dot_key_len(b".bad"), 0);
        assert_eq!(scan_dot_key_len(b""), 0);

        assert_eq!(blob_byte_from_number(0), Some(0));
        assert_eq!(blob_byte_from_number(255), Some(255));
        assert_eq!(blob_byte_from_number(-1), None);
        assert_eq!(blob_byte_from_number(256), None);

        assert!(is_valid_unlet_tail(b' '));
        assert!(is_valid_unlet_tail(b'\t'));
        assert!(is_valid_unlet_tail(b'['));
        assert!(is_valid_unlet_tail(b'.'));
        assert!(!is_valid_unlet_tail(b'='));

        assert!(!is_compound_op(None));
        assert!(!is_compound_op(Some(b'=')));
        assert!(is_compound_op(Some(b'+')));
        assert!(is_compound_op(Some(b'.')));
    }
}
