//! Quickfix public mutation, window references and GC roots share Native lifetimes.
use super::{Stack, properties, retired, setters};
use crate::options::field;
use crate::safe_facade::TypvalRef;
use crate::value::{Callback, Dict, List as Values, Value};
use core::{ffi::c_void, ptr};
use reovim_state::typed_refs::LiveWindow;

const ACTION_FREE: i32 = b'f' as i32;

/// Returns (or allocates) the location-list stack associated with window `w`.
pub(crate) fn reovim_qf_location(w: *mut c_void) -> *mut Stack {
    // SAFETY: `w` is a live `win_T*` with valid location-list fields on the editor thread.
    unsafe {
        if reovim_state::typed_refs::LiveWindow::from_raw(w).is_some_and(properties::ll_window) {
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

/// Assigns location-list stack `s` to window `w` and increments its refcount.
pub(crate) fn reovim_qf_set_location(w: *mut c_void, s: *mut Stack) {
    // SAFETY: `w` and `s` are live main-thread pointers.
    unsafe {
        *field(w, crate::quickfix::OFF_WIN_LL) = s;
        (*s).refs = (*s).refs.wrapping_add(1);
    }
}

fn clear_stack(mut w: *mut c_void, s: *mut Stack) {
    // SAFETY: `s` is a valid quickfix/loclist `Stack` and `w` is null or a live `win_T*`.
    unsafe {
        let mut qfwin = properties::reovim_qf_find_window(s);
        if !qfwin.is_null() {
            let handle = |w| LiveWindow::from_raw(w).map_or(0, LiveWindow::handle);
            let (window, shown) = (handle(w), handle(qfwin));
            if let Some(cur) = (*s).current_list_mut() {
                super::reovim_qf_free_list(cur);
            }
            super::buffer::reovim_qf_buffer_update_native(s, None);
            // Autocommands of the update can close both windows.
            qfwin = crate::value::window::reovim_win_id2wp(shown);
            if window != 0 {
                w = crate::value::window::reovim_win_id2wp(window);
                if w.is_null() {
                    return;
                }
            }
        }
        if LiveWindow::from_raw(w).is_some_and(properties::ll_window)
            && let Some(normal) = properties::find_file_window_live(s)
        {
            w = normal.as_ptr();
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

/// Updates, replaces, or frees quickfix or location-list entries.
pub(crate) fn reovim_qf_set_errors(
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
            super::reovim_qf_increment_busy();
            clear_stack(w, s);
            super::reovim_qf_decrement_busy();
            return 1;
        }
        if !items.is_null() && !(*items).is_empty() && !what.is_null() {
            crate::message::emsg_cstr(
                c"E475: Invalid argument: cannot have both a list and a \"what\" argument",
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

fn mark_stack_roots(s: &mut Stack, id: i32) -> bool {
    // SAFETY: `s` is a live `Stack` on the editor main thread during GC marking.
    unsafe {
        for l in s.slots_mut() {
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
        for l in s.slots_mut() {
            if l.has_user {
                let mut e = l.first;
                let mut n = 1;
                while !reovim_base::editor_globals::got_int() && n <= l.count && !e.is_null() {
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

/// Marks GC roots across the global quickfix stack and all window location lists.
pub extern "C" fn reovim_qf_mark(id: i32) -> bool {
    // SAFETY: Global quickfix stack and tabpage/window lists are live on the editor main thread.
    unsafe {
        let s = retired::global_stack_ptr();
        assert!(!s.is_null());
        if mark_stack_roots(&mut *s, id)
            || crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_set_ref(
                retired::qftf_cb_ptr(),
                id,
                ptr::null_mut(),
                ptr::null_mut(),
            )
        {
            return true;
        }
        for w in retired::all_tab_windows() {
            let s = retired::win_ll(w);
            if !s.is_null() && mark_stack_roots(&mut *s, id) {
                return true;
            }
            if properties::ll_window(w) {
                let s = retired::win_ll_ref(w);
                if !s.is_null() && (*s).refs == 1 && mark_stack_roots(&mut *s, id) {
                    return true;
                }
            }
        }
        false
    }
}
