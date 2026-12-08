//! Window/history lookup and entry line adjustment reuse canonical Quickfix owners.
use super::{Entry, Stack, lifecycle, properties, retired};
use crate::options::field;
use crate::value::window;
use core::{ffi::c_void, ptr};

/// Pure Safe Rust line-number adjustment for a single quickfix entry when lines
/// `first..=last` change by `amount` (or are deleted when `amount == i32::MAX`)
/// and subsequent lines shift by `after`.
#[inline]
fn adjust_entry_line(entry: &mut Entry, first: i32, last: i32, amount: i32, after: i32) {
    if entry.line >= first && entry.line <= last {
        if amount == i32::MAX {
            entry.cleared = 1;
        } else {
            entry.line = entry.line.wrapping_add(amount);
        }
    } else if after != 0 && entry.line > last {
        entry.line = entry.line.wrapping_add(after);
    }
}
unsafe fn sync_parent(w: *mut c_void) {
    unsafe {
        let p = properties::reovim_qf_find_file_window(*field(w, crate::quickfix::OFF_WIN_LL_REF));
        if !p.is_null() {
            *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                .field(reovim_state::typed_refs::win::LHISTORY) =
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LHISTORY)
        }
    }
}
unsafe fn sync_reference(p: *mut c_void) {
    unsafe {
        let s = *field::<*mut Stack>(p, crate::quickfix::OFF_WIN_LL);
        if s.is_null() {
            return;
        }
        let mut w = *crate::value::window::host::first_win();
        while !w.is_null() {
            if *field::<*mut Stack>(w, crate::quickfix::OFF_WIN_LL_REF) == s
                && crate::storage::buffer::reovim_buffer_type(
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        .cast(),
                    2,
                )
            {
                *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::LHISTORY) =
                    *reovim_state::typed_refs::WindowRef::from_raw_unchecked(p)
                        .field(reovim_state::typed_refs::win::LHISTORY);
                return;
            }
            w = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                .field(reovim_state::typed_refs::win::NEXT)
                .cast()
        }
    }
}
/// # Safety
/// `s` is a live quickfix/loclist `Stack` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_find_buffer(s: *mut Stack) -> *mut c_void {
    // SAFETY: `s` is a valid `Stack` and tabpage/window lists are live on the editor main thread.
    unsafe {
        if (*s).buffer != 0 {
            let b = window::reovim_buflist_findnr((*s).buffer);
            if !b.is_null() {
                return b;
            }
            (*s).buffer = 0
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
                if properties::reovim_qf_is_window(w, s) != 0 {
                    return *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                        .field(reovim_state::typed_refs::win::BUFFER)
                        .cast();
                }
                w = *reovim_state::typed_refs::WindowRef::from_raw_unchecked(w)
                    .field(reovim_state::typed_refs::win::NEXT)
                    .cast()
            }
            tab = *reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .field(reovim_state::typed_refs::tab::NEXT)
                .cast()
        }
        ptr::null_mut()
    }
}
/// # Safety
/// `w` is a live `win_T*` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_current(w: *mut c_void) -> i32 {
    // SAFETY: `w` and the global quickfix stack are live on the editor main thread.
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        if properties::ll_window(w) {
            s = *field(w, crate::quickfix::OFF_WIN_LL_REF);
        }
        if s.is_null() {
            return 0;
        }
        (*s).current_slot().map_or(0, |l| l.index)
    }
}
/// # Safety
/// `w` is null or a live `win_T*` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_valid_id(w: *mut c_void, id: u32) -> bool {
    // SAFETY: Global quickfix stack and current tabpage are live on the editor main thread.
    unsafe {
        let mut s = *super::global();
        if !w.is_null() {
            if !window::reovim_tabpage_win_valid(*crate::value::window::host::current_tab(), w) {
                return false;
            }
            s = *field(
                w,
                if properties::ll_window(w) {
                    crate::quickfix::OFF_WIN_LL_REF
                } else {
                    crate::quickfix::OFF_WIN_LL
                },
            );
        }
        if s.is_null() {
            return false;
        }
        (*s).id_index(id).is_some()
    }
}
/// # Safety
/// `b` is a live `buf_T*` and `w` is null or a live `win_T*` on the editor main thread.
pub unsafe extern "C" fn reovim_qf_adjust(
    b: *mut c_void,
    w: *mut c_void,
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
) -> bool {
    // SAFETY: `b`, optional `w`, and the quickfix/loclist stack are live on the editor main thread.
    unsafe {
        let mut s = *super::global();
        assert!(!s.is_null());
        let flag = if w.is_null() { 1 } else { 2 };
        let buf_ref = reovim_state::typed_refs::BufferRef::from_raw_unchecked(b);
        if *buf_ref.field(reovim_state::typed_refs::buf::HAS_QF_ENTRY) & flag == 0 {
            return false;
        }
        if !w.is_null() {
            s = *field(w, crate::quickfix::OFF_WIN_LL);
            if s.is_null() {
                return false;
            }
        }
        let target_buf = *buf_ref.field(reovim_state::typed_refs::buf::NUMBER);
        let mut found = false;
        for l in (*s).lists() {
            if l.count > 0 {
                let mut e = l.first;
                let mut n = 1;
                while !*retired::got_int_ptr() && n <= l.count && !e.is_null() {
                    if (*e).buffer == target_buf {
                        found = true;
                        adjust_entry_line(&mut *e, first, last, amount, after);
                    }
                    n += 1;
                    e = (*e).next;
                }
            }
        }
        found
    }
}
/// # Safety
/// Window and history stack are live and retain the original allocation/update services.
pub unsafe extern "C" fn reovim_qf_resize_location(w: *mut c_void, n: i32) {
    // SAFETY: `w` is a live `win_T*` on the editor main thread.
    unsafe {
        if properties::ll_window(w) {
            sync_parent(w)
        } else {
            sync_reference(w)
        }
        let s = lifecycle::reovim_qf_location(w);
        super::reovim_qf_resize(s, n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{Payload, Value};

    fn entry_at(line: i32) -> Entry {
        Entry {
            next: ptr::null_mut(),
            previous: ptr::null_mut(),
            line,
            end_line: 0,
            buffer: 1,
            column: 1,
            end_column: 0,
            number: 0,
            module: ptr::null_mut(),
            filename: ptr::null_mut(),
            pattern: ptr::null_mut(),
            text: ptr::null_mut(),
            visual: 0,
            cleared: 0,
            kind: 0,
            user: Value {
                kind: 0,
                lock: 0,
                data: Payload { number: 0 },
            },
            valid: 1,
        }
    }

    #[test]
    fn adjust_entry_line_handles_shift_delete_and_after_range() {
        let mut inside = entry_at(10);
        adjust_entry_line(&mut inside, 5, 15, 3, 7);
        assert_eq!(inside.line, 13);
        assert_eq!(inside.cleared, 0);

        let mut deleted = entry_at(10);
        adjust_entry_line(&mut deleted, 5, 15, i32::MAX, -10);
        assert_eq!(deleted.line, 10);
        assert_eq!(deleted.cleared, 1);

        let mut below = entry_at(20);
        adjust_entry_line(&mut below, 5, 15, 3, -4);
        assert_eq!(below.line, 16);

        let mut above = entry_at(2);
        adjust_entry_line(&mut above, 5, 15, 3, -4);
        assert_eq!(above.line, 2);
    }
}
