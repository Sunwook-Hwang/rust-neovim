//! Quickfix public mutation, window references and GC roots share Native lifetimes.
use super::{Stack, command, properties, setters, stacks};
use crate::safe_facade::TypvalRef;
use crate::value::{Callback, Dict, List as Values, Value};
use core::ptr;
use reovim_base::arena::WindowId;
use reovim_state::typed_refs::{LiveWindow, win};
use std::rc::Rc;

const ACTION_FREE: i32 = b'f' as i32;

/// The location stack of `window`; makes one when it has none.
pub(crate) fn reovim_qf_location(window: WindowId) -> Rc<Stack> {
    let shown = window.live().filter(|&w| properties::ll_window(w));
    if let Some(stack) = shown.and_then(|w| stacks::location(stacks::shown_in(w))) {
        return stack;
    }
    if let Some(mut w) = window.live_mut() {
        stacks::let_go(&mut w, win::LLIST_REF);
    }
    // To let go can wipe out a buffer, and with that run an autocommand that closes the window.
    let Some(mut w) = window.live_mut() else {
        return Rc::new(Stack::new_scratch());
    };
    stacks::location(stacks::of_window(w.as_ref())).unwrap_or_else(|| {
        let stack = stacks::new_location(w.as_ref().read(win::LHISTORY) as i32);
        w.write(stacks::WIN_LLIST, stack.number);
        stack
    })
}

/// Frees the lists of `s`, the stack of `window` or without one the global stack. Its quickfix
/// window stays open with an empty list.
fn clear_stack(mut window: Option<WindowId>, s: &Stack) {
    let shown = properties::find_window(s).and_then(LiveWindow::id);
    if shown.is_some() {
        if !s.has_no_entries() {
            s.with_current(|list| list.clear());
        }
        super::buffer::reovim_qf_buffer_update(s, None);
        if window.is_some_and(|window| window.live().is_none()) {
            return;
        }
    }
    let shown = shown.filter(|shown| shown.live().is_some());
    if let Some(w) = window.and_then(WindowId::live)
        && properties::ll_window(w)
        && let Some(normal) = properties::find_file_window(s)
    {
        window = normal.id();
    }
    let Some(window) = window else {
        s.clear_lists();
        s.current.set(0);
        s.count.set(0);
        return;
    };
    if let Some(mut w) = window.live_mut() {
        super::free_window(&mut w);
    }
    let Some(history) = window.live().map(|w| w.read(win::LHISTORY)) else {
        return;
    };
    let Some(mut quickfix) = shown.and_then(WindowId::live_mut) else {
        return;
    };
    let new = stacks::new_location(history as i32);
    if let Some(buffer) = quickfix.as_ref().buffer() {
        new.buffer.set(buffer.number());
    }
    stacks::let_go(&mut quickfix, win::LLIST_REF);
    quickfix.write(win::LLIST_REF, new.number);
    if Some(window) != shown
        && let Some(mut w) = window.live_mut()
    {
        stacks::keep(&mut w, stacks::WIN_LLIST, &new);
    }
}

/// Updates, replaces, or frees quickfix or location-list entries.
pub(crate) fn reovim_qf_set_errors(
    w: Option<WindowId>,
    items: *mut Values,
    action: i32,
    title: *mut u8,
    what: *mut Dict,
) -> i32 {
    // SAFETY: Caller passes valid optional `win_T*`, `List*`, `Dict*`, and `title` on the editor thread.
    unsafe {
        let s = command::stack_to_fill(w);
        if action == ACTION_FREE {
            super::stacks::enter();
            clear_stack(w, &s);
            super::stacks::leave();
            return 1;
        }
        if !items.is_null() && !(*items).is_empty() && !what.is_null() {
            crate::message::emsg_cstr(
                c"E475: Invalid argument: cannot have both a list and a \"what\" argument",
            );
            return 0;
        }
        super::stacks::enter();
        let result = if !what.is_null() {
            setters::reovim_qf_set_properties(&s, what, action, title)
        } else {
            let index = s.current.get();
            let result = setters::reovim_qf_add_entries(&s, index, items, title, action);
            if result == 1 && s.current.get() < s.count.get() {
                s.with_current(|list| list.bump_changed());
            }
            result
        };
        super::stacks::leave();
        result
    }
}

/// Marks what the lists of `s` hold; true when that has to stop.
fn mark_stack_roots(s: &Stack, id: i32) -> bool {
    let mark = |value: &mut Value| {
        TypvalRef::from_ref(value).is_complex()
            // SAFETY: a value of a list lives until the list is freed, which marking does not do.
            && unsafe {
                crate::upcalls_l4_eval::reovim_upcall_l4e_e_gc_item(
                    value,
                    id,
                    ptr::null_mut(),
                    ptr::null_mut(),
                )
            }
    };
    let all = s.capacity.get();
    s.any_list(all, |l| {
        l.context.as_deref_mut().is_some_and(mark)
            || crate::upcalls_l4_eval::reovim_upcall_l4e_e_cb_mark(&l.callback, id)
    }) || s.any_list(all, |l| {
        l.has_user
            && l.entries
                .iter_mut()
                .take_while(|_| !reovim_base::editor_globals::got_int())
                .any(|e| mark(&mut e.user))
    })
}

/// Marks what the quickfix lists and all location lists hold for the garbage collection.
pub extern "C" fn reovim_qf_mark(id: i32) -> bool {
    mark_stack_roots(&stacks::global(), id)
        || stacks::all_locations()
            .iter()
            .any(|stack| mark_stack_roots(stack, id))
}
