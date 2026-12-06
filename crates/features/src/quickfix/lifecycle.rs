//! Quickfix public mutation, window references and GC roots share Native lifetimes.
use super::{Stack, properties, retired, setters};
use crate::value::{Callback, Dict, List as Values, Value};
use core::{ffi::c_void, ptr};
unsafe fn field<T>(p: *mut c_void, n: usize) -> *mut T {
    unsafe { p.cast::<u8>().add(n).cast() }
}
unsafe fn location(w: *mut c_void) -> *mut Stack {
    unsafe {
        if properties::ll_window(w) {
            return *field(w, crate::quickfix::OFF_WIN_LL_REF);
        }
        super::reovim_qf_free_location(field(w, crate::quickfix::OFF_WIN_LL_REF));
        let slot = field::<*mut Stack>(w, crate::quickfix::OFF_WIN_LL);
        if (*slot).is_null() {
            *slot = super::reovim_qf_alloc_stack(
                1,
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LHISTORY) as i32,
            )
        }
        *slot
    }
}
unsafe fn set_location(w: *mut c_void, s: *mut Stack) {
    unsafe {
        *field(w, crate::quickfix::OFF_WIN_LL) = s;
        (*s).refs = (*s).refs.wrapping_add(1);
    }
}
unsafe fn free(mut w: *mut c_void, s: *mut Stack) {
    unsafe {
        let qfwin = properties::reovim_qf_find_window(s);
        if !qfwin.is_null() {
            if (*s).current < (*s).count {
                super::reovim_qf_free_list((*s).lists.add((*s).current as usize))
            }
            super::buffer::reovim_qf_buffer_update_native(s, ptr::null_mut());
        }
        if !w.is_null() && properties::ll_window(w) {
            let normal = properties::reovim_qf_find_file_window(s);
            if !normal.is_null() {
                w = normal
            }
        }
        super::reovim_qf_free_all(w);
        if w.is_null() {
            (*s).current = 0;
            (*s).count = 0
        } else if !qfwin.is_null() {
            let new = super::reovim_qf_alloc_stack(
                1,
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LHISTORY) as i32,
            );
            (*new).buffer = *reovim_state::typed_refs::BufferRef::from_raw_unchecked(*field(
                qfwin,
                crate::value::window::WIN_BUFFER,
            ))
            .field(reovim_state::typed_refs::buf::NUMBER);
            super::reovim_qf_free_location(field(qfwin, crate::quickfix::OFF_WIN_LL_REF));
            *field(qfwin, crate::quickfix::OFF_WIN_LL_REF) = new;
            if w != qfwin {
                set_location(w, new)
            }
        }
    }
}
unsafe fn set_errors(
    w: *mut c_void,
    items: *mut Values,
    action: i32,
    title: *mut u8,
    what: *mut Dict,
) -> i32 {
    unsafe {
        let s = if w.is_null() {
            *super::global()
        } else {
            location(w)
        };
        assert!(!s.is_null());
        if action == 102 {
            free(w, s);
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
        super::reovim_qf_increment_busy();
        let result = if !what.is_null() {
            setters::reovim_qf_set_properties(s, what, action, title)
        } else {
            let result = setters::reovim_qf_add_entries(s, (*s).current, items, title, action);
            if result == 1 {
                super::reovim_qf_changed((*s).lists.add((*s).current as usize))
            }
            result
        };
        super::reovim_qf_decrement_busy();
        result
    }
}
unsafe fn mark_value(v: *mut Value, id: i32) -> bool {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_gc_item(v, id, ptr::null_mut(), ptr::null_mut())
    }
}
unsafe fn mark_callback(cb: *mut Callback, id: i32) -> bool {
    unsafe {
        crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_set_ref(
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
unsafe fn mark_users(s: *mut Stack, id: i32) -> bool {
    unsafe {
        let mut abort = false;
        let mut index = 0;
        while index < (*s).capacity && !abort {
            let l = &mut *(*s).lists.add(index as usize);
            if l.has_user {
                let mut e = l.first;
                let mut n = 1;
                while !*retired::got_int_ptr() && n <= l.count && !e.is_null() {
                    if complex(&raw const (*e).user) {
                        abort = abort || mark_value(&raw mut (*e).user, id)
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
unsafe fn mark_context(s: *mut Stack, id: i32) -> bool {
    unsafe {
        let mut abort = false;
        let mut index = 0;
        while index < (*s).capacity && !abort {
            let l = &mut *(*s).lists.add(index as usize);
            if !l.context.is_null() && complex(l.context) {
                abort = mark_value(l.context, id)
            }
            abort = abort || mark_callback(&raw mut l.callback, id);
            index += 1;
        }
        abort
    }
}
unsafe fn mark(id: i32) -> bool {
    unsafe {
        let s = *super::global();
        assert!(!s.is_null());
        if mark_context(s, id)
            || mark_users(s, id)
            || mark_callback((&raw mut retired::qftf_cb).cast(), id)
        {
            return true;
        }
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            let mut w = if tab == *crate::value::window::host::current_tab() {
                *crate::value::window::host::first_win()
            } else {
                *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .field(reovim_state::typed_refs::tab::FIRST)
                    .cast()
            };
            while !w.is_null() {
                let s = *field::<*mut Stack>(w, crate::quickfix::OFF_WIN_LL);
                if !s.is_null() && (mark_context(s, id) || mark_users(s, id)) {
                    return true;
                }
                if properties::ll_window(w) {
                    let s = *field::<*mut Stack>(w, crate::quickfix::OFF_WIN_LL_REF);
                    if (*s).refs == 1 && (mark_context(s, id) || mark_users(s, id)) {
                        return true;
                    }
                }
                w = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            tab = *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .field(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
        false
    }
}
macro_rules! export{($name:ident,$inner:ident,($($arg:ident:$ty:ty),*)->$ret:ty)=>{
/// # Safety
/// Quickfix, window, value and GC state follow the original main-thread ownership contract.
pub unsafe extern "C" fn $name($($arg:$ty),*)->$ret{unsafe{$inner($($arg),*)}}
};}
export!(reovim_qf_location,location,(w:*mut c_void)->*mut Stack);
export!(reovim_qf_set_location,set_location,(w:*mut c_void,s:*mut Stack)->());
export!(reovim_qf_clear_stack,free,(w:*mut c_void,s:*mut Stack)->());
export!(reovim_qf_set_errors,set_errors,(w:*mut c_void,items:*mut Values,action:i32,title:*mut u8,what:*mut Dict)->i32);
export!(reovim_qf_mark_users,mark_users,(s:*mut Stack,id:i32)->bool);
export!(reovim_qf_mark_context,mark_context,(s:*mut Stack,id:i32)->bool);
export!(reovim_qf_mark,mark,(id:i32)->bool);
