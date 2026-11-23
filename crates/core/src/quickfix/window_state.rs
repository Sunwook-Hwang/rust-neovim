//! Window/history lookup and entry line adjustment reuse canonical Quickfix owners.
use super::{
    Stack,
    control::ControlHost,
    lifecycle::{self, LifecycleHost},
    properties,
};
use crate::value::window;
use core::{ffi::c_void, ptr};
unsafe fn owner(h: &ControlHost) -> &super::Host {
    unsafe { &*(*(*h.flow).parser).ownership }
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn sync_parent(h: &ControlHost, w: *mut c_void) {
    unsafe {
        let p = properties::reovim_qf_find_file_window(*field(w, owner(h).window_reference), h);
        if !p.is_null() {
            *field::<i64>(p, h.window_history) = *field(w, h.window_history)
        }
    }
}
unsafe fn sync_reference(h: &ControlHost, p: *mut c_void) {
    unsafe {
        let s = *field::<*mut Stack>(p, owner(h).window_list);
        if s.is_null() {
            return;
        }
        let windows = &*(*h.flow).windows;
        let mut w = *windows.first_win;
        while !w.is_null() {
            if *field::<*mut Stack>(w, owner(h).window_reference) == s
                && crate::storage::buffer::reovim_buffer_type(
                    *field(w, windows.win_buffer),
                    2,
                    (*h.flow).buffer,
                )
            {
                *field::<i64>(w, h.window_history) = *field(p, h.window_history);
                return;
            }
            w = *field(w, windows.win_next)
        }
    }
}
unsafe fn find_buffer(h: &ControlHost, s: *mut Stack) -> *mut c_void {
    unsafe {
        let windows = &*(*h.flow).windows;
        if (*s).buffer != 0 {
            let b = window::reovim_buflist_findnr((*s).buffer, windows);
            if !b.is_null() {
                return b;
            }
            (*s).buffer = 0
        }
        let mut tab = *windows.first_tab;
        while !tab.is_null() {
            let mut w = if tab == *windows.current_tab {
                *windows.first_win
            } else {
                *field(tab, windows.tab_first)
            };
            while !w.is_null() {
                if properties::reovim_qf_is_window(w, s, h) != 0 {
                    return *field(w, windows.win_buffer);
                }
                w = *field(w, windows.win_next)
            }
            tab = *field(tab, windows.tab_next)
        }
        ptr::null_mut()
    }
}
unsafe fn current(h: &ControlHost, w: *mut c_void) -> i32 {
    unsafe {
        let mut s = *owner(h).global;
        assert!(!s.is_null());
        if properties::ll_window(h, w) {
            s = *field(w, owner(h).window_reference)
        }
        (*(*s).lists.add((*s).current as usize)).index
    }
}
unsafe fn valid(h: &ControlHost, w: *mut c_void, id: u32) -> bool {
    unsafe {
        let mut s = *owner(h).global;
        if !w.is_null() {
            let windows = &*(*h.flow).windows;
            if !window::reovim_tabpage_win_valid(*windows.current_tab, w, windows) {
                return false;
            }
            s = *field(
                w,
                if properties::ll_window(h, w) {
                    owner(h).window_reference
                } else {
                    owner(h).window_list
                },
            );
        }
        if s.is_null() {
            return false;
        }
        super::reovim_qf_id_index(s, id) >= 0
    }
}
unsafe fn adjust(
    h: &ControlHost,
    b: *mut c_void,
    w: *mut c_void,
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
) -> bool {
    unsafe {
        let o = owner(h);
        let f = &*h.flow;
        let mut s = *o.global;
        assert!(!s.is_null());
        let flag = if w.is_null() { 1 } else { 2 };
        if *field::<i32>(b, f.buffer_entry) & flag == 0 {
            return false;
        }
        if !w.is_null() {
            s = *field(w, o.window_list);
            if s.is_null() {
                return false;
            }
        }
        let mut found = false;
        let mut index = 0;
        while index < (*s).count {
            let l = &*(*s).lists.add(index as usize);
            if l.count > 0 {
                let mut e = l.first;
                let mut n = 1;
                while !*h.interrupted && n <= l.count && !e.is_null() {
                    if (*e).buffer == *field::<i32>(b, (*f.windows).buf_number) {
                        found = true;
                        if (*e).line >= first && (*e).line <= last {
                            if amount == i32::MAX {
                                (*e).cleared = 1
                            } else {
                                (*e).line = (*e).line.wrapping_add(amount)
                            }
                        } else if after != 0 && (*e).line > last {
                            (*e).line = (*e).line.wrapping_add(after)
                        }
                    }
                    n += 1;
                    e = (*e).next;
                }
            }
            index += 1;
        }
        found
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Live Native window/buffer fields and Quickfix chains satisfy the original contracts.
#[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const ControlHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_qf_sync_parent,sync_parent,(w:*mut c_void)->());
export!(reovim_qf_sync_reference,sync_reference,(w:*mut c_void)->());
export!(reovim_qf_find_buffer,find_buffer,(s:*mut Stack)->*mut c_void);
export!(reovim_qf_current,current,(w:*mut c_void)->i32);
export!(reovim_qf_valid_id,valid,(w:*mut c_void,id:u32)->bool);
export!(reovim_qf_adjust,adjust,(b:*mut c_void,w:*mut c_void,first:i32,last:i32,amount:i32,after:i32)->bool);
/// # Safety
/// Window and history stack are live and retain the original allocation/update services.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_resize_location(
    w: *mut c_void,
    n: i32,
    h: *const LifecycleHost,
) {
    unsafe {
        let c = &*(*(*h).setters).control;
        if properties::ll_window(c, w) {
            sync_parent(c, w)
        } else {
            sync_reference(c, w)
        }
        let s = lifecycle::reovim_qf_location(w, h);
        super::reovim_qf_resize(s, n, owner(c));
    }
}
