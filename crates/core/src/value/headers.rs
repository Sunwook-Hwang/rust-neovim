//! Original typval inline accessors share the existing Native layouts.
use super::*;
use crate::value::TypedPayload;
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
pub unsafe extern "C" fn reovim_header_list_ref(list: *mut List) {
    unsafe {
        if !list.is_null() {
            (*list).refs = (*list).refs.wrapping_add(1);
        }
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
pub unsafe extern "C" fn reovim_header_list_result(value: *mut Value, list: *mut List) {
    unsafe {
        (*value).set_payload(TypedPayload::List(list));
        reovim_header_list_ref(list);
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
pub unsafe extern "C" fn reovim_header_list_lock(list: *mut List, lock: i32, debug: bool) {
    unsafe {
        if list.is_null() {
            if debug {
                assert_eq!(lock, 2);
            }
        } else {
            (*list).lock = lock;
        }
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
pub unsafe extern "C" fn reovim_header_checked_float(
    value: *const Value,
    output: *mut f64,
    error: unsafe extern "C" fn(),
) -> bool {
    unsafe {
        match (*value).payload() {
            TypedPayload::Float(float) => {
                *output = float;
                true
            }
            TypedPayload::Number(number) => {
                *output = number as f64;
                true
            }
            _ => {
                error();
                false
            }
        }
    }
}
