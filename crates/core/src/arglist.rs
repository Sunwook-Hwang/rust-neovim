//! Window-local and shared argument lists. Neovim owns all entry and filename storage.
mod all;
mod commands;
mod edit;
mod index;
mod platform;
mod query;

use crate::allocation::{AllocationHost, reovim_xfree, reovim_xmalloc};
use crate::garray::{ArrayHost, GArray, clear, grow, reovim_ga_init};
use crate::input::os::{OsHost, reovim_os_breakcheck};
use crate::options::{field, load};
use crate::value::window::{
    WindowHost, reovim_buf_set_name, reovim_buflist_add, reovim_buflist_findnr,
};
use core::{ffi::c_void, ptr};

#[repr(C)]
struct Entry {
    name: *mut u8,
    number: i32,
}

#[repr(C)]
struct ArgList {
    entries: GArray,
    refs: i32,
    id: i32,
}

#[repr(C)]
struct Host {
    allocation: *const AllocationHost,
    arrays: *const ArrayHost,
    windows: *const WindowHost,
    global: *mut ArgList,
    max_id: *mut i32,
    locked: *mut bool,
    had_last: *mut bool,
    interrupted: *const bool,
    lock_error: unsafe extern "C" fn(),
    input: *const OsHost,
    adjust_slashes: Option<unsafe extern "C" fn(*mut u8)>,
    paths: *const crate::paths::NativePathHost,
    win_index_invalid: usize,
    options: *const crate::options::OptionHost,
    pattern: unsafe extern "C-unwind" fn(*const u8, *const u8, *mut u8, i32) -> *mut u8,
    no_match: unsafe extern "C" fn(*const u8),
    full_compare: unsafe extern "C" fn(*mut u8, *mut u8, bool, bool) -> i32,
}

unsafe fn list_of(win: *mut c_void, h: &Host) -> *mut ArgList {
    unsafe { load(win, (*h.windows).win_alist) }
}

unsafe fn current_list(h: &Host) -> *mut ArgList {
    unsafe { list_of(*(*h.windows).current_win, h) }
}

unsafe fn entry(list: *mut ArgList, index: i32) -> *mut Entry {
    unsafe { (*list).entries.data.cast::<Entry>().add(index as usize) }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_check_locked(h: &Host) -> i32 {
    unsafe {
        if *h.locked {
            (h.lock_error)();
            return 0;
        }
        1
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_clear(list: *mut ArgList, h: &Host) {
    unsafe {
        if reovim_arglist_check_locked(h) == 0 {
            return;
        }
        if !(*list).entries.data.is_null() {
            for i in 0..(*list).entries.len {
                reovim_xfree((*entry(list, i)).name.cast(), h.allocation);
            }
        }
        clear(h.arrays, &raw mut (*list).entries);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_init(list: *mut ArgList, h: &Host) {
    unsafe {
        reovim_ga_init(
            h.arrays,
            &raw mut (*list).entries,
            size_of::<Entry>() as i32,
            5,
        )
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_unlink(list: *mut ArgList, h: &Host) {
    unsafe {
        if list != h.global {
            (*list).refs -= 1;
            if (*list).refs <= 0 {
                reovim_arglist_clear(list, h);
                reovim_xfree(list.cast(), h.allocation);
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_new(h: &Host) {
    unsafe {
        let win = *(*h.windows).current_win;
        let list = reovim_xmalloc(size_of::<ArgList>(), h.allocation).cast::<ArgList>();
        *field(win, (*h.windows).win_alist) = list;
        (*list).refs = 1;
        *h.max_id += 1;
        (*list).id = *h.max_id;
        reovim_arglist_init(list, h);
    }
}

const LISTED: i32 = 2;
const REUSE_CURRENT: i32 = 1;

unsafe fn set_locked(win: *mut c_void, locked: bool, h: &Host) {
    unsafe {
        *h.locked = locked;
        *field(win, (*h.windows).win_locked) = locked;
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_add(
    list: *mut ArgList,
    name: *mut u8,
    set_number: i32,
    h: &Host,
) {
    unsafe {
        let win = *(*h.windows).current_win;
        if name.is_null() || reovim_arglist_check_locked(h) == 0 {
            return;
        }
        set_locked(win, true, h);
        if let Some(adjust) = h.adjust_slashes {
            adjust(name);
        }
        (*entry(list, (*list).entries.len)).name = name;
        if set_number > 0 {
            let flags = LISTED | if set_number == 2 { REUSE_CURRENT } else { 0 };
            let number = reovim_buflist_add(name, flags, h.windows);
            (*entry(list, (*list).entries.len)).number = number;
        }
        (*list).entries.len += 1;
        set_locked(win, false, h);
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_set(
    list: *mut ArgList,
    count: i32,
    files: *mut *mut u8,
    use_current: i32,
    numbers: *const i32,
    number_count: i32,
    h: &Host,
) {
    unsafe {
        if reovim_arglist_check_locked(h) == 0 {
            return;
        }
        reovim_arglist_clear(list, h);
        grow(h.arrays, &raw mut (*list).entries, count);
        for i in 0..count {
            if *h.interrupted {
                for j in i..count {
                    reovim_xfree((*files.add(j as usize)).cast(), h.allocation);
                }
                break;
            }
            let name = *files.add(i as usize);
            if !numbers.is_null() && i < number_count {
                *h.locked = true;
                reovim_buf_set_name(*numbers.add(i as usize), name, h.windows);
                *h.locked = false;
            }
            reovim_arglist_add(list, name, if use_current != 0 { 2 } else { 1 }, h);
            reovim_os_breakcheck(h.input);
        }
        reovim_xfree(files.cast(), h.allocation);
        if list == h.global {
            *h.had_last = false;
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_add_list(
    count: i32,
    files: *mut *mut u8,
    after: i32,
    will_edit: bool,
    h: &Host,
) {
    unsafe {
        let windows = &*h.windows;
        let old_count = (*current_list(h)).entries.len;
        if reovim_arglist_check_locked(h) == 0 {
            return;
        }
        let win = *windows.current_win;
        let list = list_of(win, h);
        grow(h.arrays, &raw mut (*list).entries, count);
        let current = current_list(h);
        let len = (*current).entries.len;
        let after = after.clamp(0, len);
        if after < len {
            ptr::copy(
                entry(current, after),
                entry(current, after + count),
                (len - after) as usize,
            );
        }
        set_locked(win, true, h);
        let flags = LISTED | if will_edit { REUSE_CURRENT } else { 0 };
        for i in 0..count {
            let name = *files.add(i as usize);
            (*entry(current_list(h), after + i)).name = name;
            // BufAdd can switch the current window while the original window stays locked.
            let number = reovim_buflist_add(name, flags, h.windows);
            (*entry(current_list(h), after + i)).number = number;
        }
        set_locked(win, false, h);
        (*list_of(win, h)).entries.len += count;
        let index = field::<i32>(win, windows.win_arg_index);
        if old_count > 0 && *index >= after {
            *index += count;
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_name(item: *const Entry, h: &Host) -> *mut u8 {
    unsafe {
        let buf = reovim_buflist_findnr((*item).number, h.windows);
        if !buf.is_null() {
            let name = load::<*mut u8>(buf, (*h.windows).buf_fname);
            if !name.is_null() {
                return name;
            }
        }
        (*item).name
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_get_name(index: i32, h: &Host) -> *mut u8 {
    unsafe {
        let list = current_list(h);
        if !(0..(*list).entries.len).contains(&index) {
            return ptr::null_mut();
        }
        reovim_arglist_name(entry(list, index), h)
    }
}
