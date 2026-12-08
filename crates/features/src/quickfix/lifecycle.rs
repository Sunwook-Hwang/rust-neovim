//! Quickfix public mutation, window references and GC roots share Native lifetimes.
use super::{Stack, properties, retired, setters};
use crate::options::field;
use crate::safe_facade::TypvalRef;
use crate::value::{Callback, Dict, List as Values, Value};
use core::{ffi::c_void, ptr};

const ACTION_FREE: i32 = b'f' as i32;

/// # Safety
/// `w` is a live `win_T*` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_location(w: *mut c_void) -> *mut Stack {
    // SAFETY: `w` is a live `win_T*` with valid location-list fields on the editor thread.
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
            );
        }
        *slot
    }
}

/// # Safety
/// `w` is a live `win_T*` and `s` is a valid location-list `Stack*`.
pub unsafe extern "C" fn reovim_qf_set_location(w: *mut c_void, s: *mut Stack) {
    // SAFETY: `w` and `s` are live main-thread pointers.
    unsafe {
        *field(w, crate::quickfix::OFF_WIN_LL) = s;
        (*s).refs = (*s).refs.wrapping_add(1);
    }
}

unsafe fn clear_stack(mut w: *mut c_void, s: *mut Stack) {
    // SAFETY: `s` is a valid quickfix/loclist `Stack` and `w` is null or a live `win_T*`.
    unsafe {
        let qfwin = properties::reovim_qf_find_window(s);
        if !qfwin.is_null() {
            if let Some(cur) = (*s).current_list_mut() {
                super::reovim_qf_free_list(cur);
            }
            super::buffer::reovim_qf_buffer_update_native(s, ptr::null_mut());
        }
        if !w.is_null() && properties::ll_window(w) {
            let normal = properties::reovim_qf_find_file_window(s);
            if !normal.is_null() {
                w = normal;
            }
        }
        super::reovim_qf_free_all(w);
        if w.is_null() {
            (*s).current = 0;
            (*s).count = 0;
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
                reovim_qf_set_location(w, new);
            }
        }
    }
}

/// # Safety
/// Quickfix, window, value and GC state follow the original main-thread ownership contract.
pub unsafe extern "C" fn reovim_qf_set_errors(
    w: *mut c_void,
    items: *mut Values,
    action: i32,
    title: *mut u8,
    what: *mut Dict,
) -> i32 {
    // SAFETY: Caller passes valid optional `win_T*`, `List*`, `Dict*`, and `title` on the editor thread.
    unsafe {
        let s = if w.is_null() {
            *super::global()
        } else {
            reovim_qf_location(w)
        };
        assert!(!s.is_null());
        if action == ACTION_FREE {
            clear_stack(w, s);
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
            if result == 1
                && let Some(list) = (*s).current_list_mut()
            {
                list.bump_changed();
            }
            result
        };
        super::reovim_qf_decrement_busy();
        result
    }
}

unsafe fn mark_stack_roots(s: *mut Stack, id: i32) -> bool {
    // SAFETY: `s` is a live `Stack` on the editor main thread during GC marking.
    unsafe {
        for l in (*s).slots_mut() {
            if !l.context.is_null()
                && TypvalRef::from_ref(&*l.context).is_complex()
                && crate::upcalls_l4_eval::reovim_upcall_l4e_e_gc_item(
                    l.context,
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            {
                return true;
            }
            if crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_set_ref(
                &raw mut l.callback,
                id,
                ptr::null_mut(),
                ptr::null_mut(),
            ) {
                return true;
            }
        }
        for l in (*s).slots_mut() {
            if l.has_user {
                let mut e = l.first;
                let mut n = 1;
                while !*retired::got_int_ptr() && n <= l.count && !e.is_null() {
                    if TypvalRef::from_ref(&(*e).user).is_complex()
                        && crate::upcalls_l4_eval::reovim_upcall_l4e_e_gc_item(
                            &raw mut (*e).user,
                            id,
                            ptr::null_mut(),
                            ptr::null_mut(),
                        )
                    {
                        return true;
                    }
                    n += 1;
                    e = (*e).next;
                }
            }
        }
        false
    }
}

/// # Safety
/// Quickfix, window, value and GC state follow the original main-thread ownership contract.
pub unsafe extern "C" fn reovim_qf_mark(id: i32) -> bool {
    // SAFETY: Global quickfix stack and tabpage/window lists are live on the editor main thread.
    unsafe {
        let s = *super::global();
        assert!(!s.is_null());
        if mark_stack_roots(s, id)
            || crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_set_ref(
                retired::qftf_cb.get().cast::<Callback>(),
                id,
                ptr::null_mut(),
                ptr::null_mut(),
            )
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
                if !s.is_null() && mark_stack_roots(s, id) {
                    return true;
                }
                if properties::ll_window(w) {
                    let s = *field::<*mut Stack>(w, crate::quickfix::OFF_WIN_LL_REF);
                    if !s.is_null() && (*s).refs == 1 && mark_stack_roots(s, id) {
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
