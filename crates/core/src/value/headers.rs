//! Original typval inline accessors share the existing Native layouts.
use super::*;
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_result(value: *mut Value, list: *mut List) {
    unsafe {
        (*value).kind = LIST;
        (*value).data.list = list;
        reovim_header_list_ref(list);
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_locked(list: *const List) -> i32 {
    unsafe { if list.is_null() { 2 } else { (*list).lock } }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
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
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_set_copyid(list: *mut List, copyid: i32) {
    unsafe {
        (*list).copy_id = copyid;
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_length(list: *const List) -> i32 {
    unsafe { list_len(list) }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_copyid(list: *const List) -> i32 {
    unsafe { (*list).copy_id }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_copy(list: *const List) -> *mut List {
    unsafe { (*list).copy_list }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_index(list: *const List, index: i32) -> i32 {
    unsafe {
        let mut index = index;
        let length = list_len(list);
        if index < 0 {
            index = index.wrapping_add(length);
        }
        if index < 0 || index >= length {
            -1
        } else {
            index
        }
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_watched(list: *const List) -> bool {
    unsafe { !list.is_null() && !(*list).watch.is_null() }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_first(list: *const List) -> *mut ListItem {
    unsafe {
        if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).first
        }
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_list_last(list: *const List) -> *mut ListItem {
    unsafe {
        if list.is_null() {
            ptr::null_mut()
        } else {
            (*list).last
        }
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_dict_result(value: *mut Value, dict: *mut Dict) {
    unsafe {
        (*value).kind = DICT;
        (*value).data.dict = dict;
        if !dict.is_null() {
            (*dict).refs = (*dict).refs.wrapping_add(1);
        }
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_dict_length(dict: *const Dict) -> core::ffi::c_long {
    unsafe { dict_len(dict) as core::ffi::c_long }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_dict_watched(dict: *const Dict) -> bool {
    unsafe {
        !dict.is_null() && (*dict).watchers.next != ptr::addr_of!((*dict).watchers).cast_mut()
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_blob_result(value: *mut Value, blob: *mut Blob) {
    unsafe {
        blob_set_ret(value, blob);
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_blob_length(blob: *const Blob) -> i32 {
    unsafe { blob_len(blob) }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_blob_get(blob: *const Blob, index: i32) -> u8 {
    unsafe { *(*blob).array.data.cast::<u8>().offset(index as isize) }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_blob_set(blob: *mut Blob, index: i32, byte: u8) {
    unsafe {
        *(*blob).array.data.cast::<u8>().offset(index as isize) = byte;
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_initialize(value: *mut Value) {
    unsafe {
        if !value.is_null() {
            ptr::write_bytes(value, 0, 1);
        }
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_checked_float(
    value: *const Value,
    output: *mut f64,
    error: unsafe extern "C" fn(),
) -> bool {
    unsafe {
        match (*value).kind {
            FLOAT => {
                *output = (*value).data.float;
                true
            }
            NUMBER => {
                *output = (*value).data.number as f64;
                true
            }
            _ => {
                error();
                false
            }
        }
    }
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_watcher_node(
    node: *mut Queue,
) -> *mut expression::DictWatcher {
    unsafe {
        node.cast::<u8>()
            .sub(offset_of!(expression::DictWatcher, node))
            .cast()
    }
}
#[unsafe(no_mangle)]
pub extern "C" fn reovim_header_is_function(value: Value) -> bool {
    matches!(value.kind, FUNC | PARTIAL)
}
/// # Safety
/// Inputs follow the original typval accessor contract: non-null pointers
/// address live Native records, and mutation targets are exclusively owned.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_header_string_length(value: *const Value, debug: bool) -> usize {
    unsafe {
        if debug {
            assert_eq!((*value).kind, STRING);
        }
        let string = (*value).data.string;
        if string.is_null() {
            0
        } else {
            crate::text::length(string)
        }
    }
}
