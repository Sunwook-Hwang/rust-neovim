//! Recursive value locks share Native depth state across reentrant diagnostics.
use super::expr_types::Partial;
use super::*;
use crate::value::TypedPayload;
use crate::value::list_items::Held;
use crate::value::list_walk::ListWalk;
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
                        let mut at = 0;
                        while let Some(value) = (*list).items.get_mut(at) {
                            item_lock(value, deep.wrapping_sub(1), lock, check_refs);
                            at += 1;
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
    /// The list whose values the comparisons name by index.
    list: *mut List,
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
        error,
        list
    }
);

pub type SortCallback = unsafe extern "C" fn(*const c_void, *const c_void, *const c_void) -> i32;
#[cfg(unix)]
pub use crate::ffi::libc_ext::readlink;
pub use crate::ffi::libc_ext::{fclose, fread, strcoll, strtod};
fn stable_result(a: usize, b: usize, result: i32) -> i32 {
    if result == 0 {
        if a > b { 1 } else { -1 }
    } else {
        result
    }
}
/// What a value with nothing below it counts as in the mode "n": a Number as itself, a Float as the
/// digits that `string()` shows, and any other as zero.
fn numeric_rank(value: &Value) -> f64 {
    match value.payload() {
        TypedPayload::Number(number) => number as f64,
        TypedPayload::Float(float) if float.is_finite() => {
            let float = crate::message::FormatArg::Float(float);
            let text = crate::message::format_message(c"%g", &[float]);
            core::str::from_utf8(&text)
                .ok()
                .and_then(|text| text.parse().ok())
                .unwrap_or(0.0)
        }
        _ => 0.0,
    }
}
/// The rank of every value in the mode "n". `None` when one is a container: its text can raise an
/// error, and does so at every comparison.
fn numeric_ranks(list: &List) -> Option<Vec<f64>> {
    list.iter()
        .map(|value| value.is_leaf().then(|| numeric_rank(value)))
        .collect()
}
/// Compares two values without a function of the script: no script code runs.
#[inline(always)]
fn compare_values(info: &SortInfo, first: &Value, second: &Value) -> i32 {
    let (av, bv) = (
        ptr::from_ref(first).cast_mut(),
        ptr::from_ref(second).cast_mut(),
    );
    // SAFETY: both are live values, which the conversions only read; a text they allocate is
    // released here.
    unsafe {
        let result;
        if info.numbers {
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
        } else if info.floating {
            let first = reovim_tv_get_float(av);
            let second = reovim_tv_get_float(bv);
            result = if first == second {
                0
            } else if first > second {
                1
            } else {
                -1
            };
        } else if info.numeric {
            let rank = |value: *mut Value| {
                if !(*value).is_leaf() {
                    // The text starts with no digit, but the attempt can raise an error.
                    crate::allocation::xfree(
                        crate::upcalls_l4_eval::reovim_upcall_l4e_x_encode_tv2string(
                            value,
                            ptr::null_mut(),
                        )
                        .cast(),
                    );
                }
                numeric_rank(&*value)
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
            result = if info.locale {
                strcoll(first, second)
            } else if info.ignorecase != 0 {
                // C uses STRICMP here, not the UTF-8 aware mb_strcmp_ic.
                crate::text::case_compare::strcasecmp(first, second)
            } else {
                (crate::value::host::compare_string())(false, first, second)
            };
            crate::allocation::xfree(owned_a.cast());
            crate::allocation::xfree(owned_b.cast());
        }
        result
    }
}
/// What the function of the script says about the two values that `fill` puts into its arguments,
/// which this releases. The function may change the list.
unsafe fn call_compare(info: *mut SortInfo, fill: impl FnOnce(&mut [Value; 3])) -> i32 {
    unsafe {
        let partial = (*info).partial;
        let name = if partial.is_null() {
            (*info).function
        } else {
            crate::upcalls_l4_eval::reovim_upcall_l4e_x_partial_name(partial).cast_const()
        };
        let mut argv = [Value::new(TypedPayload::Unknown); 3];
        fill(&mut argv);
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
        let mut result = 0;
        if status == 0 {
            (*info).error = true;
        } else {
            let number = reovim_tv_get_number_chk(&value, ptr::addr_of_mut!((*info).error));
            result = number.signum() as i32;
        }
        if (*info).error {
            result = crate::value::typval_retired::ctrl_hf::compare_fail();
        }
        crate::value::typval_retired::entry_tv_clear(&mut value);
        result
    }
}
/// Compares two values of the slice that `context` refers to.
unsafe extern "C" fn compare_plain(
    context: *const c_void,
    a: *const c_void,
    b: *const c_void,
) -> i32 {
    unsafe {
        let info = &**crate::value::typval_retired::ctrl_hf::sort_info();
        let values = *context.cast::<&[Value]>();
        let (a, b) = (*a.cast::<usize>(), *b.cast::<usize>());
        let result = compare_values(info, &values[a], &values[b]);
        stable_result(a, b, result)
    }
}
/// Compares two values that `context` holds, by the places they had when the sort began.
unsafe extern "C" fn compare_function(
    context: *const c_void,
    a: *const c_void,
    b: *const c_void,
) -> i32 {
    unsafe {
        let info = *crate::value::typval_retired::ctrl_hf::sort_info();
        if (*info).error {
            return 0;
        }
        let held = &*context.cast::<Held>();
        let (a, b) = (*a.cast::<usize>(), *b.cast::<usize>());
        let result = call_compare(info, |argv| {
            let items = &(*(*info).list).items;
            for (arg, at) in argv.iter_mut().zip([a, b]) {
                items.held(held, at, |value| value.clone_into(arg));
            }
        });
        stable_result(a, b, result)
    }
}
pub unsafe extern "C" fn do_sort(list: *mut List, info: *mut SortInfo) {
    unsafe {
        (*info).error = false;
        (*info).list = list;
        let length = (*list).items.len();
        let mut order: Vec<usize> = (0..length).collect();
        let plain = (*info).function.is_null() && (*info).partial.is_null();
        let numeric = plain && (*info).numeric && !(*info).numbers && !(*info).floating;
        if let Some(ranks) = numeric.then(|| numeric_ranks(&*list)).flatten() {
            let rank = |at: &usize| ranks.get(*at);
            // No rank is NaN, and the two zeros are equal.
            order.sort_by(|a, b| {
                rank(a)
                    .partial_cmp(&rank(b))
                    .unwrap_or(core::cmp::Ordering::Equal)
            });
        } else if plain {
            let values = (*list).items.as_slice();
            (crate::value::typval_retired::ctrl_hf::sort_array())(
                order.as_mut_ptr().cast(),
                length,
                core::mem::size_of::<usize>(),
                ptr::from_ref(&values).cast(),
                compare_plain,
            );
        } else {
            // The function may change the list. The values it had before are sorted, those that
            // left it meanwhile too, and what came to it does not stay.
            let held = (*list).items.hold();
            (crate::value::typval_retired::ctrl_hf::sort_array())(
                order.as_mut_ptr().cast(),
                length,
                core::mem::size_of::<usize>(),
                ptr::from_ref(&held).cast(),
                compare_function,
            );
            if (*info).error {
                (*list).items.unhold(&held);
            } else {
                let mut added = (*list).items.settle(&held, &order);
                while let Some(mut value) = added.pop() {
                    value.clear();
                }
                return;
            }
        }
        if (*info).error {
            (crate::value::typval_retired::reovim_value_message)(
                c"E702: Sort compare function failed".as_ptr().cast(),
            );
            return;
        }
        (*list).items.reorder(&order);
    }
}
/// Whether two values compare as the same. On its own, so that a list of Numbers does not pay for it.
#[inline(never)]
fn are_same(info: &SortInfo, first: &Value, second: &Value) -> bool {
    compare_values(info, first, second) == 0
}
/// uniq() without a function of the script. The list stays as it is while the values are compared.
fn uniq_plain(items: &mut ListItems, info: &SortInfo) {
    let as_text = !info.locale && !info.numeric && !info.numbers && !info.floating;
    let mut same = Vec::new();
    let mut values = items.iter();
    let Some(mut last) = values.next() else {
        return;
    };
    let mut at = 0;
    values.for_each(|value| {
        at += 1;
        // Two Numbers have the same text only when they are the same.
        let is_same = if as_text && last.kind == NUMBER && value.kind == NUMBER {
            last.as_number() == value.as_number()
        } else {
            are_same(info, last, value)
        };
        if is_same {
            same.push(at);
        } else {
            last = value;
        }
    });
    if !same.is_empty() {
        let mut gone = items.remove_all(&same);
        while let Some(mut value) = gone.pop() {
            value.clear();
        }
    }
}
pub unsafe extern "C" fn do_uniq(list: *mut List, info: *mut SortInfo) {
    unsafe {
        (*info).error = false;
        if (*info).function.is_null() && (*info).partial.is_null() {
            return uniq_plain(&mut (*list).items, &*info);
        }
        (*info).list = list;
        let Some(mut walk) = ListWalk::starting_at(&Value::new(TypedPayload::List(list)), 1) else {
            return;
        };
        while walk.step_to_new(|_| ()).is_some() {
            // The first value of the list has none before it that could be the same.
            let places = walk
                .position()
                .and_then(|at| Some((at.checked_sub(1)?, at)));
            let items = &raw const (*list).items;
            let result = places.map_or(1, |(previous, at)| {
                call_compare(info, |argv| {
                    for (arg, at) in argv.iter_mut().zip([previous, at]) {
                        if let Some(value) = (*items).get(at) {
                            value.clone_into(arg);
                        }
                    }
                })
            });
            if result == 0 {
                if let Some(mut same) = walk.take() {
                    same.clear();
                }
            } else {
                walk.keep();
            }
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
            let length = list_len(list);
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
