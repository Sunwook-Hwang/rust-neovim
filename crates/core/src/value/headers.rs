//! Original typval inline accessors share the existing Native layouts.
use super::*;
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
