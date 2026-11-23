//! Vimscript queries over global, local and shared argument lists.
use super::{ArgList, Entry, Host, current_list, list_of, reovim_arglist_name};
use crate::allocation::{reovim_xmalloc, reovim_xstrdup};
use crate::options::load;
use crate::value::{
    Value, reovim_tv_get_number_chk, reovim_tv_list_alloc_ret, reovim_tv_list_append_string,
    window::{reovim_find_tabwin, reovim_find_win_by_nr_or_id},
};
use core::ptr;

unsafe fn selected_list(window: *mut Value, h: &Host) -> *mut ArgList {
    unsafe {
        match (*window).kind {
            0 => current_list(h),
            1 if (*window).data.number == -1 => h.global,
            _ => {
                let win = reovim_find_win_by_nr_or_id(window, h.windows);
                if win.is_null() {
                    ptr::null_mut()
                } else {
                    list_of(win, h)
                }
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_argc(args: *mut Value, result: *mut Value, h: &Host) {
    unsafe {
        let list = selected_list(args, h);
        (*result).data.number = if list.is_null() {
            -1
        } else {
            i64::from((*list).entries.len)
        };
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_argidx(result: *mut Value, h: &Host) {
    unsafe {
        let w = &*h.windows;
        (*result).data.number = i64::from(load::<i32>(*w.current_win, w.win_arg_index));
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_id(args: *mut Value, result: *mut Value, h: &Host) {
    unsafe {
        (*result).data.number = -1;
        let win = reovim_find_tabwin(args, args.add(1), h.windows);
        if !win.is_null() {
            (*result).data.number = i64::from((*list_of(win, h)).id);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_as_list(
    items: *mut Entry,
    count: i32,
    result: *mut Value,
    h: &Host,
) {
    unsafe {
        let v = (*h.windows).values;
        let list = reovim_tv_list_alloc_ret(v, result, count as isize);
        if !items.is_null() {
            for i in 0..count {
                reovim_tv_list_append_string(
                    v,
                    list,
                    reovim_arglist_name(items.add(i as usize), h),
                    -1,
                );
            }
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_argv(args: *mut Value, result: *mut Value, h: &Host) {
    unsafe {
        if (*args).kind == 0 {
            let list = current_list(h);
            reovim_arglist_as_list((*list).entries.data.cast(), (*list).entries.len, result, h);
            return;
        }
        let list = selected_list(args.add(1), h);
        let (items, count) = if list.is_null() {
            (ptr::null_mut(), -1)
        } else {
            ((*list).entries.data.cast::<Entry>(), (*list).entries.len)
        };
        (*result).kind = 2;
        (*result).data.string = ptr::null_mut();
        let index = reovim_tv_get_number_chk((*h.windows).values, args, ptr::null_mut()) as i32;
        if !items.is_null() && (0..count).contains(&index) {
            let name = reovim_arglist_name(items.add(index as usize), h);
            (*result).data.string = reovim_xstrdup(name, h.allocation);
        } else if index == -1 {
            reovim_arglist_as_list(items, count, result, h);
        }
    }
}

#[unsafe(no_mangle)]
unsafe extern "C" fn reovim_arglist_all(h: &Host) -> *mut u8 {
    unsafe {
        let mut out = ptr::null_mut::<u8>();
        loop {
            let mut len = 0;
            let list = current_list(h);
            for idx in 0..(*list).entries.len {
                let mut name = reovim_arglist_name(super::entry(list, idx), h);
                if name.is_null() {
                    continue;
                }
                if len != 0 {
                    if !out.is_null() {
                        *out.add(len) = b' ';
                    }
                    len += 1;
                }
                while *name != 0 {
                    let byte = *name;
                    if matches!(byte, b' ' | b'`') || (h.adjust_slashes.is_none() && byte == b'\\')
                    {
                        if !out.is_null() {
                            *out.add(len) = b'\\';
                        }
                        len += 1;
                    }
                    if !out.is_null() {
                        *out.add(len) = byte;
                    }
                    len += 1;
                    name = name.add(1);
                }
            }
            if !out.is_null() {
                *out.add(len) = 0;
                return out;
            }
            out = reovim_xmalloc(len + 1, h.allocation).cast();
        }
    }
}
