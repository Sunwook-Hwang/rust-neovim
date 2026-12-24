//! Recursive value locks share Native depth state across reentrant diagnostics.
use super::expr_types::Partial;
use super::*;
use crate::value::TypedPayload;
/// Pure Safe Rust lock mutation preserving `VAR_FIXED` (2) immutability.
fn change_lock(value: &mut i32, lock: bool) {
    if *value != 2 {
        *value = i32::from(lock);
    }
}

/// Pure Safe Rust guard checking whether a container's lock may be mutated under `check_refs`.
#[inline]
fn can_mutate_container_lock(refs: i32, check_refs: bool) -> bool {
    !(check_refs && refs > 1)
}

/// Pure Safe Rust check whether `item_lock` should recurse into child elements (`deep < 0 || deep > 1`).
#[inline]
fn should_recurse_lock(deep: i32) -> bool {
    !(0..=1).contains(&deep)
}
pub unsafe extern "C" fn item_lock(value: *mut Value, deep: i32, lock: bool, check_refs: bool) {
    unsafe {
        if crate::value::typval_retired::ctrl_hf::depth()
            .load(core::sync::atomic::Ordering::Relaxed)
            >= crate::value::typval_retired::ctrl_hf::max_depth()
        {
            (crate::value::typval_retired::reovim_value_message)(
                crate::value::typval_retired::ctrl_hf::nested_error(),
            );
            return;
        }
        if deep == 0 {
            return;
        }
        crate::value::typval_retired::ctrl_hf::depth()
            .fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        change_lock(&mut (*value).lock, lock);
        match (*value).kind {
            BLOB => {
                let blob = (*value).blob_ptr();
                if !blob.is_null() && can_mutate_container_lock((*blob).refs, check_refs) {
                    change_lock(&mut (*blob).lock, lock);
                }
            }
            LIST => {
                let list = (*value).list_ptr();
                if !list.is_null() && can_mutate_container_lock((*list).refs, check_refs) {
                    change_lock(&mut (*list).lock, lock);
                    if should_recurse_lock(deep) {
                        let mut item = (*list).first;
                        while !item.is_null() {
                            item_lock(
                                ptr::addr_of_mut!((*item).value),
                                deep.wrapping_sub(1),
                                lock,
                                check_refs,
                            );
                            item = (*item).next;
                        }
                    }
                }
            }
            DICT => {
                let dict = (*value).dict_ptr();
                if !dict.is_null() && can_mutate_container_lock((*dict).refs, check_refs) {
                    change_lock(&mut (*dict).lock, lock);
                    if should_recurse_lock(deep) {
                        let table = ptr::addr_of_mut!((*dict).table);
                        let mut remaining = (*table).used;
                        let mut item = (*table).array;
                        while remaining != 0 {
                            let key = (*item).key;
                            if !key.is_null() && key != crate::value::host::removed() {
                                remaining -= 1;
                                let entry = key
                                    .byte_sub(core::mem::offset_of!(DictItem, key))
                                    .cast_mut()
                                    .cast::<DictItem>();
                                item_lock(
                                    ptr::addr_of_mut!((*entry).value),
                                    deep.wrapping_sub(1),
                                    lock,
                                    check_refs,
                                );
                            }
                            item = item.add(1);
                        }
                    }
                }
            }
            UNKNOWN => std::process::abort(),
            _ => {}
        }
        crate::value::typval_retired::ctrl_hf::depth()
            .fetch_sub(1, core::sync::atomic::Ordering::Relaxed);
    }
}
/// # Safety
/// Tagged value and its reachable containers follow Native lock and reference-count invariants.
pub use item_lock as reovim_value_item_lock;
#[repr(C)]
pub struct SortInfo {
    ignorecase: i32,
    locale: bool,
    numeric: bool,
    numbers: bool,
    floating: bool,
    function: *const u8,
    partial: *mut Partial,
    selfdict: *mut Dict,
    error: bool,
}
pub unsafe extern "C" fn parse_sort_args(args: *mut Value, info: *mut SortInfo) -> i32 {
    unsafe {
        (*info).ignorecase = 0;
        (*info).locale = false;
        (*info).numeric = false;
        (*info).numbers = false;
        (*info).floating = false;
        (*info).function = ptr::null();
        (*info).partial = ptr::null_mut();
        (*info).selfdict = ptr::null_mut();
        let arg = args.add(1);
        if (*arg).kind == UNKNOWN {
            return 1;
        }
        if (*arg).kind == FUNC {
            (*info).function = (*arg).text_ptr();
        } else if (*arg).kind == PARTIAL {
            (*info).partial = (*arg).partial_ptr();
        } else {
            let mut error = false;
            let number = reovim_tv_get_number_chk(arg, &mut error) as i32;
            if error {
                return 0;
            }
            if number == 1 {
                (*info).ignorecase = 1;
            } else if (*arg).kind != NUMBER {
                (*info).function = get_string(&*arg, false);
            } else if number != 0 {
                (crate::value::typval_retired::reovim_value_message)(
                    crate::value::typval_retired::ctrl_hf::invalid_argument(),
                );
                return 0;
            }
            let function = (*info).function;
            if !function.is_null() {
                if *function == 0 {
                    (*info).function = ptr::null();
                } else if *function.add(1) == 0 {
                    match *function {
                        b'n' => {
                            (*info).numeric = true;
                            (*info).function = ptr::null();
                        }
                        b'N' => {
                            (*info).numbers = true;
                            (*info).function = ptr::null();
                        }
                        b'f' => {
                            (*info).floating = true;
                            (*info).function = ptr::null();
                        }
                        b'i' => {
                            (*info).ignorecase = 1;
                            (*info).function = ptr::null();
                        }
                        b'l' => {
                            (*info).locale = true;
                            (*info).function = ptr::null();
                        }
                        _ => {}
                    }
                }
            }
        }
        if (*args.add(2)).kind != UNKNOWN {
            if !crate::value::arg_check::ArgType::Dict.check(&*args.add(2), 2) {
                return 0;
            }
            (*info).selfdict = (*args.add(2)).dict_ptr();
        }
        1
    }
}
/// # Safety
/// Three Native argument slots and the mutable sort-info record are valid.
pub use self::parse_sort_args as reovim_value_parse_sort;
crate::foundations::layout!(
    reovim_sort_info_layout,
    SortInfo {
        ignorecase,
        locale,
        numeric,
        numbers,
        floating,
        function,
        partial,
        selfdict,
        error
    }
);

#[repr(C)]
#[derive(Clone, Copy)]
pub struct SortItem {
    item: *mut ListItem,
    index: i32,
}
pub type SortCallback = unsafe extern "C" fn(*const c_void, *const c_void, *const c_void) -> i32;
#[cfg(unix)]
pub use crate::ffi::libc_ext::readlink;
pub use crate::ffi::libc_ext::{fclose, fread, strcoll, strtod};
fn stable_result(a: &SortItem, b: &SortItem, result: i32, keep_zero: bool) -> i32 {
    if result == 0 && !keep_zero {
        if a.index > b.index { 1 } else { -1 }
    } else {
        result
    }
}
pub unsafe extern "C" fn item_compare(a: *const c_void, b: *const c_void, keep_zero: bool) -> i32 {
    unsafe {
        let info = *crate::value::typval_retired::ctrl_hf::sort_info();
        let a = a.cast::<SortItem>();
        let b = b.cast::<SortItem>();
        let av = ptr::addr_of_mut!((*(*a).item).value);
        let bv = ptr::addr_of_mut!((*(*b).item).value);
        let result;
        if (*info).numbers {
            let mut error = false;
            let first = reovim_tv_get_number_chk(av, &mut error);
            error = false;
            let second = reovim_tv_get_number_chk(bv, &mut error);
            result = if first == second {
                0
            } else if first > second {
                1
            } else {
                -1
            };
        } else if (*info).floating {
            let first = reovim_tv_get_float(av);
            let second = reovim_tv_get_float(bv);
            result = if first == second {
                0
            } else if first > second {
                1
            } else {
                -1
            };
        } else if (*info).numeric {
            // A Number counts as itself and a String as zero; only other kinds are worth a text.
            let rank = |value: *mut Value| match (*value).payload() {
                TypedPayload::Number(number) => number as f64,
                TypedPayload::Text(_) => 0.0,
                _ => {
                    let text = crate::upcalls_l4_eval::reovim_upcall_l4e_x_encode_tv2string(
                        value,
                        ptr::null_mut(),
                    );
                    let rank = if text.is_null() {
                        0.0
                    } else {
                        strtod(text, &mut ptr::null_mut())
                    };
                    crate::allocation::xfree(text.cast());
                    rank
                }
            };
            let (first, second) = (rank(av), rank(bv));
            result = if first == second {
                0
            } else if first > second {
                1
            } else {
                -1
            };
        } else {
            let mut owned_a = ptr::null_mut();
            let mut owned_b = ptr::null_mut();
            let mut first;
            if (*av).kind == STRING {
                first = if (*bv).kind != STRING {
                    c"'".as_ptr().cast()
                } else {
                    (*av).text_ptr().cast_const()
                };
            } else {
                owned_a = crate::upcalls_l4_eval::reovim_upcall_l4e_x_encode_tv2string(
                    av,
                    ptr::null_mut(),
                );
                first = owned_a;
            }
            let mut second;
            if (*bv).kind == STRING {
                second = if (*av).kind != STRING {
                    c"'".as_ptr().cast()
                } else {
                    (*bv).text_ptr().cast_const()
                };
            } else {
                owned_b = crate::upcalls_l4_eval::reovim_upcall_l4e_x_encode_tv2string(
                    bv,
                    ptr::null_mut(),
                );
                second = owned_b;
            }
            if first.is_null() {
                first = c"".as_ptr().cast();
            }
            if second.is_null() {
                second = c"".as_ptr().cast();
            }
            result = if (*info).locale {
                strcoll(first, second)
            } else if (*info).ignorecase != 0 {
                // C uses STRICMP here, not the UTF-8 aware mb_strcmp_ic.
                crate::text::case_compare::strcasecmp(first, second)
            } else {
                (crate::value::host::compare_string())(false, first, second)
            };
            crate::allocation::xfree(owned_a.cast());
            crate::allocation::xfree(owned_b.cast());
        }
        stable_result(&*a, &*b, result, keep_zero)
    }
}
pub unsafe extern "C" fn item_compare_function(
    a: *const c_void,
    b: *const c_void,
    keep_zero: bool,
) -> i32 {
    unsafe {
        let info = *crate::value::typval_retired::ctrl_hf::sort_info();
        if (*info).error {
            return 0;
        }
        let a = a.cast::<SortItem>();
        let b = b.cast::<SortItem>();
        let partial = (*info).partial;
        let name = if partial.is_null() {
            (*info).function
        } else {
            crate::upcalls_l4_eval::reovim_upcall_l4e_x_partial_name(partial).cast_const()
        };
        let mut argv = [Value::new(TypedPayload::Unknown); 3];
        reovim_tv_copy(ptr::addr_of!((*(*a).item).value), &mut argv[0]);
        reovim_tv_copy(ptr::addr_of!((*(*b).item).value), &mut argv[1]);
        let mut value = Value::new(TypedPayload::Unknown);
        let mut execution = expr_types::FuncExec::evaluated();
        execution.partial = partial;
        execution.selfdict = (*info).selfdict;
        let status = crate::upcalls_l4_eval::reovim_upcall_l4e_x_user_call_func(
            name,
            -1,
            &mut value,
            2,
            argv.as_mut_ptr(),
            &mut execution,
        );
        crate::value::typval_retired::entry_tv_clear(&mut argv[0]);
        crate::value::typval_retired::entry_tv_clear(&mut argv[1]);
        let mut result;
        if status == 0 {
            result = crate::value::typval_retired::ctrl_hf::compare_fail();
            (*info).error = true;
        } else {
            let number = reovim_tv_get_number_chk(&value, ptr::addr_of_mut!((*info).error));
            result = if number > 0 {
                1
            } else if number < 0 {
                -1
            } else {
                0
            };
        }
        if (*info).error {
            result = crate::value::typval_retired::ctrl_hf::compare_fail();
        }
        crate::value::typval_retired::entry_tv_clear(&mut value);
        stable_result(&*a, &*b, result, keep_zero)
    }
}
/// # Safety
/// Sort info is active; uniq passes item pointers and never reads the absent index.
pub use self::item_compare as reovim_value_compare;
/// # Safety
/// User comparator state, items and function-call hosts follow Native ownership.
pub use self::item_compare_function as reovim_value_compare_function;
unsafe extern "C" fn compare_plain(
    _context: *const c_void,
    a: *const c_void,
    b: *const c_void,
) -> i32 {
    unsafe { item_compare(a, b, false) }
}
unsafe extern "C" fn compare_function(
    _context: *const c_void,
    a: *const c_void,
    b: *const c_void,
) -> i32 {
    unsafe { item_compare_function(a, b, false) }
}
pub unsafe extern "C" fn do_sort(list: *mut List, info: *mut SortInfo) {
    unsafe {
        let length = (*list).len as usize;
        let array = crate::allocation::xmalloc(length * core::mem::size_of::<SortItem>())
            .cast::<SortItem>();
        let mut item = (*list).first;
        let mut i = 0;
        while !item.is_null() {
            array.add(i).write(SortItem {
                item,
                index: i as i32,
            });
            i += 1;
            item = (*item).next;
        }
        (*info).error = false;
        let callback: SortCallback = if (*info).function.is_null() && (*info).partial.is_null() {
            compare_plain
        } else {
            compare_function
        };
        (crate::value::typval_retired::ctrl_hf::sort_array())(
            array.cast(),
            length,
            core::mem::size_of::<SortItem>(),
            ptr::null(),
            callback,
        );
        if !(*info).error {
            (*list).first = ptr::null_mut();
            (*list).last = ptr::null_mut();
            (*list).idx_item = ptr::null_mut();
            (*list).len = 0;
            for i in 0..length {
                reovim_tv_list_append(list, (*array.add(i)).item);
            }
        } else {
            (crate::value::typval_retired::reovim_value_message)(
                c"E702: Sort compare function failed".as_ptr().cast(),
            );
        }
        crate::allocation::xfree(array.cast());
    }
}
pub unsafe extern "C" fn do_uniq(list: *mut List, info: *mut SortInfo) {
    unsafe {
        (*info).error = false;
        let user = !(*info).function.is_null() || !(*info).partial.is_null();
        // Parsed mode fields are immutable for this invocation; callbacks may
        // change error state, so only the comparison policy is read once.
        let integer_equality =
            !(*info).locale && !(*info).numeric && !(*info).numbers && !(*info).floating;
        let mut item = (*(*list).first).next;
        while !item.is_null() {
            let previous = (*item).prev;
            let first = ptr::addr_of!(previous).cast();
            let second = ptr::addr_of!(item).cast();
            let result = if user {
                item_compare_function(first, second, true)
            } else if integer_equality
                && (*previous).value.kind == NUMBER
                && (*item).value.kind == NUMBER
            {
                // Integer string representations are unique, and uniq only needs
                // equality. Keep callbacks and non-default comparison modes intact.
                i32::from((*previous).value.as_number() != (*item).value.as_number())
            } else {
                item_compare(first, second, true)
            };
            item = if result == 0 {
                reovim_tv_list_item_remove(list, item)
            } else {
                (*item).next
            };
            if (*info).error {
                (crate::value::typval_retired::reovim_value_message)(
                    c"E882: Uniq compare function failed".as_ptr().cast(),
                );
                break;
            }
        }
    }
}
pub unsafe extern "C" fn sort_uniq(args: *mut Value, result: *mut Value, sort: bool) {
    unsafe {
        if (*args).kind != LIST {
            (crate::value::typval_retired::reovim_value_string_error)(
                crate::value::typval_retired::ctrl_hf::list_error(),
                if sort {
                    c"sort()".as_ptr().cast()
                } else {
                    c"uniq()".as_ptr().cast()
                },
            );
            return;
        }
        let mut local = core::mem::MaybeUninit::<SortInfo>::uninit();
        let info = local.as_mut_ptr();
        let old = *crate::value::typval_retired::ctrl_hf::sort_info();
        *crate::value::typval_retired::ctrl_hf::sort_info() = info;
        'operation: {
            let list = (*args).list_ptr();
            let locked = if list.is_null() { 2 } else { (*list).lock };
            if (crate::value::typval_retired::reovim_value_lock)(
                locked,
                if sort {
                    c"sort() argument".as_ptr().cast()
                } else {
                    c"uniq() argument".as_ptr().cast()
                },
                crate::value::TV_TRANSLATE,
            ) {
                break 'operation;
            }
            (*result).set_payload(TypedPayload::List(list));
            if !list.is_null() {
                (*list).refs += 1;
            }
            let length = if list.is_null() { 0 } else { (*list).len };
            if length <= 1 {
                break 'operation;
            }
            if parse_sort_args(args, info) == 0 {
                break 'operation;
            }
            if sort {
                do_sort(list, info);
            } else {
                do_uniq(list, info);
            }
        }
        *crate::value::typval_retired::ctrl_hf::sort_info() = old;
    }
}
/// # Safety
/// Active list and comparator info are valid for Native sorting callbacks.
pub use do_sort as reovim_value_do_sort;
/// # Safety
/// Uniq list has at least two live items and active comparator state.
pub use do_uniq as reovim_value_do_uniq;
/// # Safety
/// Native argument slots and result follow sort()/uniq() ownership and lock rules.
pub use sort_uniq as reovim_value_sort_uniq;
crate::foundations::layout!(reovim_sort_item_layout, SortItem { item, index });

/// # Safety
/// Function/partial owns the references prescribed by the Native clear traversal.
pub unsafe extern "C" fn reovim_value_clear_func_start(
    value: *mut Value,
    function: *mut u8,
) -> i32 {
    unsafe {
        (*value).lock = 0;
        if (*value).kind == PARTIAL {
            let partial = (*value).partial_ptr();
            if !partial.is_null() && (*partial).refs.get() > 1 {
                (*partial).refs.update(|refs| refs - 1);
                (*value).forget_payload();
                return 1;
            }
        } else {
            if !function.is_null() {
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_func_unref(core::ffi::CStr::from_ptr(
                    function.cast(),
                ));
            }
            if function.cast_const() != crate::value::typval_retired::ctrl_hf::empty_string() {
                crate::allocation::xfree(function.cast());
            }
            (*value).forget_payload();
        }
        2
    }
}
/// # Safety
/// Partial's dictionary and arguments have already been traversed using copy_id.
pub unsafe extern "C" fn reovim_value_clear_func_end(value: *mut Value, copy_id: i32) {
    unsafe {
        if (*value).kind == PARTIAL {
            let partial = (*value).partial_ptr();
            if partial.is_null() {
                return;
            }
            assert!((*partial).dict.is_null() || (*(*partial).dict).copy_id == copy_id);
            (*partial).dict = ptr::null_mut();
            (*partial).argc = 0;
            assert!((*partial).refs.get() <= 1);
            crate::upcalls_l4_eval::reovim_upcall_l4e_e_partial_unref(partial.cast());
            (*value).forget_payload();
            assert_eq!((*value).lock, 0);
        }
    }
}
/// # Safety
/// Non-NULL value is a list whose traversal has finished.
pub unsafe extern "C" fn reovim_value_clear_list_end(value: *mut Value) {
    unsafe {
        if !value.is_null() {
            assert_eq!((*value).kind, LIST);
            reovim_tv_list_unref((*value).list_ptr());
            (*value).forget_payload();
        }
    }
}
/// # Safety
/// Dictionary location is either writable or the Native no-location sentinel.
pub unsafe extern "C" fn reovim_value_clear_dict_end(
    _value: *mut Value,
    dict: *mut *mut Dict,
    sentinel: *const c_void,
) {
    unsafe {
        if dict.cast_const().cast::<c_void>() != sentinel {
            reovim_tv_dict_unref(*dict);
            *dict = ptr::null_mut();
        }
    }
}
/// # Safety
/// Dictionary location is live and owns the empty container being cleared.
pub unsafe extern "C" fn reovim_value_clear_empty_dict(value: *mut Value, dict: *mut *mut Dict) {
    unsafe {
        reovim_tv_dict_unref(*dict);
        *dict = ptr::null_mut();
        if !value.is_null() {
            (*value).lock = 0;
        }
    }
}

fn get_string(value: &Value, checked: bool) -> *const u8 {
    let buf = if checked {
        crate::value::typval_retired::ctrl_hf::checked_buffer()
    } else {
        crate::value::typval_retired::ctrl_hf::unchecked_buffer()
    };
    // SAFETY: `value` is a live `Value` and `buf` is the matching thread-local scratch buffer.
    let text = unsafe { reovim_tv_get_string_buf_chk(value, buf) };
    if !checked && text.is_null() {
        crate::value::host::empty()
    } else {
        text
    }
}
macro_rules! support{($symbol:ident,($($arg:ident:$ty:ty),*)->$ret:ty,$body:block)=>{
 /// # Safety
 /// Original Native support arguments and host-owned buffers remain valid for this call.
 #[allow(unused_variables)]
 pub unsafe extern "C" fn $symbol($($arg:$ty),*)->$ret{unsafe{$body}}
};}
support!(reovim_value_keys,(args:*mut Value,result:*mut Value)->(),{
    crate::upcalls_l4_eval::reovim_upcall_l4e_x_tv_dict2list(args, result, 0)
});
support!(reovim_value_values,(args:*mut Value,result:*mut Value)->(),{
    crate::upcalls_l4_eval::reovim_upcall_l4e_x_tv_dict2list(args, result, 1)
});
support!(reovim_value_sort,(args:*mut Value,result:*mut Value)->(),{
    sort_uniq(args, result, true)
});
support!(reovim_value_uniq,(args:*mut Value,result:*mut Value)->(),{
    sort_uniq(args, result, false)
});
support!(reovim_value_dict_add_str,(dict:*mut Dict,key:*const u8,length:usize,text:*const u8)->i32,{
    reovim_tv_dict_add_str_len(dict, key, length, text, -1)
});
support!(reovim_value_dict_wrong_name,(dict:*mut Dict,value:*mut Value,name:*const u8)->i32,{
    i32::from(
        (dict == crate::upcalls_l4_eval::reovim_upcall_l4e_x_global_dict()
            || ptr::addr_of_mut!((*dict).table)
                == crate::upcalls_l4_eval::reovim_upcall_l4e_x_user_get_funccal_local_ht())
            && matches!((*value).kind, FUNC | PARTIAL)
            && crate::upcalls_l4_eval::reovim_upcall_l4e_x_var_wrong_func_name(name, true),
    )
});
support!(reovim_value_bool,(value:*const Value)->i64,{
    reovim_tv_get_number_chk(value, ptr::null_mut())
});
support!(reovim_value_bool_checked,(value:*const Value,error:*mut bool)->i64,{
    reovim_tv_get_number_chk(value, error)
});
support!(reovim_value_number,(value:*const Value)->i64,{
    let mut error = false;
    reovim_tv_get_number_chk(value, &mut error)
});
support!(reovim_value_get_string,(value:*const Value)->*const u8,{
    value.as_ref().map_or_else(crate::value::host::empty, |v| get_string(v, false))
});
support!(reovim_value_string_checked,(value:*const Value)->*const u8,{
    value.as_ref().map_or(ptr::null(), |v| get_string(v, true))
});
support!(reovim_value_string_buffer,(value:*const Value,buffer:*mut u8)->*const u8,{
    let result = reovim_tv_get_string_buf_chk(value, buffer);
    if result.is_null() {
        crate::value::host::empty()
    } else {
        result
    }
});

pub mod clear;

pub use clear::reovim_value_clear_full;
