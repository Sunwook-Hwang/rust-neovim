//! Quickfix public mutation, window references and GC roots share Native lifetimes.
use super::{
    Stack,
    control::ControlHost,
    properties,
    setters::{self, SetHost},
};
use crate::value::{Callback, Dict, List as Values, Value, expression::evaluator};
use core::{ffi::c_void, mem::size_of, ptr};
#[repr(C)]
pub struct LifecycleHost {
    pub setters: *const SetHost,
    pub callback: *mut Callback,
}
unsafe fn control(h: &LifecycleHost) -> &ControlHost {
    unsafe { &*(*h.setters).control }
}
unsafe fn owner(h: &LifecycleHost) -> &super::Host {
    unsafe { &*(*(*control(h).flow).parser).ownership }
}
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn location(h: &LifecycleHost, w: *mut c_void) -> *mut Stack {
    unsafe {
        let o = owner(h);
        let c = control(h);
        if properties::ll_window(c, w) {
            return *field(w, o.window_reference);
        }
        super::reovim_qf_free_location(field(w, o.window_reference), o);
        let slot = field::<*mut Stack>(w, o.window_list);
        if (*slot).is_null() {
            *slot = super::reovim_qf_alloc_stack(1, *field::<i64>(w, c.window_history) as i32, o)
        }
        *slot
    }
}
unsafe fn set_location(h: &LifecycleHost, w: *mut c_void, s: *mut Stack) {
    unsafe {
        *field(w, owner(h).window_list) = s;
        (*s).refs = (*s).refs.wrapping_add(1);
    }
}
unsafe fn free(h: &LifecycleHost, mut w: *mut c_void, s: *mut Stack) {
    unsafe {
        let c = control(h);
        let o = owner(h);
        let windows = &*(*c.flow).windows;
        let qfwin = properties::reovim_qf_find_window(s, c);
        if !qfwin.is_null() {
            if (*s).current < (*s).count {
                super::reovim_qf_free_list((*s).lists.add((*s).current as usize), o)
            }
            super::buffer::reovim_qf_buffer_update_native(s, ptr::null_mut());
        }
        if !w.is_null() && properties::ll_window(c, w) {
            let normal = properties::reovim_qf_find_file_window(s, c);
            if !normal.is_null() {
                w = normal
            }
        }
        super::reovim_qf_free_all(w, o);
        if w.is_null() {
            (*s).current = 0;
            (*s).count = 0
        } else if !qfwin.is_null() {
            let new = super::reovim_qf_alloc_stack(1, *field::<i64>(w, c.window_history) as i32, o);
            (*new).buffer = *field::<i32>(*field(qfwin, windows.win_buffer), windows.buf_number);
            super::reovim_qf_free_location(field(qfwin, o.window_reference), o);
            *field(qfwin, o.window_reference) = new;
            if w != qfwin {
                set_location(h, w, new)
            }
        }
    }
}
unsafe fn set_errors(
    h: &LifecycleHost,
    w: *mut c_void,
    items: *mut Values,
    action: i32,
    title: *mut u8,
    what: *mut Dict,
) -> i32 {
    unsafe {
        let s = if w.is_null() {
            *owner(h).global
        } else {
            location(h, w)
        };
        assert!(!s.is_null());
        if action == 102 {
            free(h, w, s);
            return 1;
        }
        if !items.is_null() && (*items).len != 0 && !what.is_null() {
            crate::message::emsg(
                c"E475: Invalid argument: cannot have both a list and a \"what\" argument"
                    .as_ptr()
                    .cast(),
            );
            return 0;
        }
        super::reovim_qf_increment_busy(owner(h));
        let result = if !what.is_null() {
            setters::reovim_qf_set_properties(s, what, action, title, h.setters)
        } else {
            let result =
                setters::reovim_qf_add_entries(s, (*s).current, items, title, action, h.setters);
            if result == 1 {
                super::reovim_qf_changed((*s).lists.add((*s).current as usize))
            }
            result
        };
        super::reovim_qf_decrement_busy(owner(h));
        result
    }
}
unsafe fn mark_value(h: &LifecycleHost, v: *mut Value, id: i32) -> bool {
    unsafe {
        evaluator::gc::reovim_gc_item(
            (*(*h.setters).evaluator).gc,
            v,
            id,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}
unsafe fn mark_callback(h: &LifecycleHost, cb: *mut Callback, id: i32) -> bool {
    unsafe {
        evaluator::reovim_set_ref_in_callback(
            (*h.setters).evaluator,
            cb,
            id,
            ptr::null_mut(),
            ptr::null_mut(),
        )
    }
}
unsafe fn complex(v: *const Value) -> bool {
    unsafe { (*v).kind != 1 && (*v).kind != 2 && (*v).kind != 6 }
}
unsafe fn mark_users(h: &LifecycleHost, s: *mut Stack, id: i32) -> bool {
    unsafe {
        let mut abort = false;
        let mut index = 0;
        while index < (*s).capacity && !abort {
            let l = &mut *(*s).lists.add(index as usize);
            if l.has_user {
                let mut e = l.first;
                let mut n = 1;
                while !*control(h).interrupted && n <= l.count && !e.is_null() {
                    if complex(&raw const (*e).user) {
                        abort = abort || mark_value(h, &raw mut (*e).user, id)
                    }
                    n += 1;
                    e = (*e).next;
                }
            }
            index += 1;
        }
        abort
    }
}
unsafe fn mark_context(h: &LifecycleHost, s: *mut Stack, id: i32) -> bool {
    unsafe {
        let mut abort = false;
        let mut index = 0;
        while index < (*s).capacity && !abort {
            let l = &mut *(*s).lists.add(index as usize);
            if !l.context.is_null() && complex(l.context) {
                abort = mark_value(h, l.context, id)
            }
            abort = abort || mark_callback(h, &raw mut l.callback, id);
            index += 1;
        }
        abort
    }
}
unsafe fn mark(h: &LifecycleHost, id: i32) -> bool {
    unsafe {
        let o = owner(h);
        let s = *o.global;
        assert!(!s.is_null());
        if mark_context(h, s, id) || mark_users(h, s, id) || mark_callback(h, h.callback, id) {
            return true;
        }
        let windows = &*(*control(h).flow).windows;
        let mut tab = *windows.first_tab;
        while !tab.is_null() {
            let mut w = if tab == *windows.current_tab {
                *windows.first_win
            } else {
                *field(tab, windows.tab_first)
            };
            while !w.is_null() {
                let s = *field::<*mut Stack>(w, o.window_list);
                if !s.is_null() && (mark_context(h, s, id) || mark_users(h, s, id)) {
                    return true;
                }
                if properties::ll_window(control(h), w) {
                    let s = *field::<*mut Stack>(w, o.window_reference);
                    if (*s).refs == 1 && (mark_context(h, s, id) || mark_users(h, s, id)) {
                        return true;
                    }
                }
                w = *field(w, windows.win_next);
            }
            tab = *field(tab, windows.tab_next);
        }
        false
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Quickfix, window, value and GC state follow the original main-thread ownership contract.
#[unsafe(no_mangle)]pub unsafe extern "C" fn $name($($arg:$ty,)*host:*const LifecycleHost)->$ret{unsafe{$inner(&*host,$($arg),*)}}
};}
export!(reovim_qf_location,location,(w:*mut c_void)->*mut Stack);
export!(reovim_qf_set_location,set_location,(w:*mut c_void,s:*mut Stack)->());
export!(reovim_qf_clear_stack,free,(w:*mut c_void,s:*mut Stack)->());
export!(reovim_qf_set_errors,set_errors,(w:*mut c_void,items:*mut Values,action:i32,title:*mut u8,what:*mut Dict)->i32);
export!(reovim_qf_mark_users,mark_users,(s:*mut Stack,id:i32)->bool);
export!(reovim_qf_mark_context,mark_context,(s:*mut Stack,id:i32)->bool);
export!(reovim_qf_mark,mark,(id:i32)->bool);
/// # Safety
/// Output has room for capacity elements and is writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn reovim_qf_lifecycle_layout(out: *mut usize, capacity: usize) -> usize {
    let a = [
        size_of::<LifecycleHost>(),
        core::mem::align_of::<LifecycleHost>(),
        core::mem::offset_of!(LifecycleHost, setters),
        core::mem::offset_of!(LifecycleHost, callback),
    ];
    if capacity >= a.len() {
        unsafe { ptr::copy_nonoverlapping(a.as_ptr(), out, a.len()) }
    }
    a.len()
}
