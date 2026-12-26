//! Window/history lookup and entry line adjustment reuse canonical Quickfix owners.
use super::stacks;
use super::{Entry, Stack, lifecycle, open, properties, retired};
use crate::options::field;
use crate::value::TypedPayload;
use crate::value::window;
use core::{ffi::c_void, ptr};
use reovim_base::arena::WindowId;
use reovim_base::buffer_store::BufferNumber;
use reovim_state::typed_refs::{
    BufferRef, BufferTypeKind, LiveBuffer, LiveWindow, WindowRef, buf, win,
};

/// Pure Safe Rust line-number adjustment for a single quickfix entry when lines
/// `first..=last` change by `amount` (or are deleted when `amount == i32::MAX`)
/// and subsequent lines shift by `after`.
#[inline]
fn adjust_entry_line(entry: &mut Entry, first: i32, last: i32, amount: i32, after: i32) {
    if entry.line >= first && entry.line <= last {
        if amount == i32::MAX {
            entry.cleared = true;
        } else {
            entry.line = entry.line.wrapping_add(amount);
        }
    } else if after != 0 && entry.line > last {
        entry.line = entry.line.wrapping_add(after);
    }
}
/// The window with the file takes 'lhistory' from its location list window `w`.
fn sync_parent(w: LiveWindow<'_>) {
    let parent = stacks::location(stacks::shown_in(w))
        .and_then(|stack| properties::find_file_window(&stack))
        .and_then(LiveWindow::id)
        .and_then(WindowId::live_mut);
    if let Some(mut parent) = parent {
        parent.write(win::LHISTORY, w.read(win::LHISTORY));
    }
}
/// The location list window of `p` takes 'lhistory' from it.
fn sync_reference(p: LiveWindow<'_>) {
    let list_window = stacks::location(stacks::of_window(p))
        .and_then(|stack| properties::find_window(&stack))
        .and_then(LiveWindow::id)
        .and_then(WindowId::live_mut);
    if let Some(mut w) = list_window {
        w.write(win::LHISTORY, p.read(win::LHISTORY));
    }
}
/// The buffer that shows the current list of `s`, null without one.
pub(super) fn reovim_qf_find_buffer(s: &Stack) -> *mut c_void {
    if s.buffer.get() != 0 {
        if let Some(buffer) = BufferNumber::from(s.buffer.get()).get() {
            return buffer.as_ptr();
        }
        s.buffer.set(0);
    }
    retired::all_tab_windows()
        .find(|&w| properties::reovim_qf_is_window(w, s))
        .map_or(ptr::null_mut(), retired::win_buffer)
}
/// The number of the current entry in the list of a quickfix window.
pub(crate) fn reovim_qf_current(w: Option<LiveWindow<'_>>) -> i32 {
    let stack = match w.filter(|&w| properties::ll_window(w)) {
        Some(w) => stacks::location(stacks::shown_in(w)),
        None => Some(stacks::global()),
    };
    stack
        .and_then(|stack| stack.with_current(|l| l.index))
        .unwrap_or(0)
}
/// Whether the stack of `window`, or without one the global stack, has the list `id`. The window
/// must be in the current tab page.
pub(super) fn reovim_qf_valid_id(window: Option<WindowId>, id: u32) -> bool {
    let stack = match window {
        Some(_) => window::host::windows_live_iter()
            .find(|w| w.id() == window)
            .and_then(properties::window_stack),
        None => Some(stacks::global()),
    };
    stack.is_some_and(|stack| stack.index_of_id(id).is_some())
}
/// Moves the entries for a changed range of lines of `buffer`, in the location list of `window` or
/// without one in the quickfix lists.
pub(crate) fn reovim_qf_adjust(
    buffer: LiveBuffer<'_>,
    window: Option<LiveWindow<'_>>,
    first: i32,
    last: i32,
    amount: i32,
    after: i32,
) -> bool {
    let flag = if window.is_none() { 1 } else { 2 };
    if buffer.read(buf::HAS_QF_ENTRY) & flag == 0 {
        return false;
    }
    let stack = match window {
        Some(window) => stacks::location(stacks::of_window(window)),
        None => Some(stacks::global()),
    };
    let Some(stack) = stack else {
        return false;
    };
    let target_buf = buffer.read(buf::NUMBER);
    let mut found = false;
    stack.any_list(stack.count.get(), |l| {
        for e in &mut l.entries {
            if reovim_base::editor_globals::got_int() {
                break;
            }
            if e.buffer == target_buf {
                found = true;
                adjust_entry_line(e, first, last, amount, after);
            }
        }
        false
    });
    found
}
/// 'lhistory' of the window `w` has changed.
pub(crate) fn reovim_qf_resize_location(w: LiveWindow<'_>, n: i32) {
    if properties::ll_window(w) {
        sync_parent(w);
    } else {
        sync_reference(w);
    }
    if let Some(window) = w.id() {
        super::reovim_qf_resize(&lifecycle::reovim_qf_location(window), n);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry_at(line: i32) -> Entry {
        Entry {
            line,
            buffer: 1,
            column: 1,
            valid: true,
            ..Entry::default()
        }
    }

    #[test]
    fn adjust_entry_line_handles_shift_delete_and_after_range() {
        let mut inside = entry_at(10);
        adjust_entry_line(&mut inside, 5, 15, 3, 7);
        assert_eq!(inside.line, 13);
        assert!(!inside.cleared);

        let mut deleted = entry_at(10);
        adjust_entry_line(&mut deleted, 5, 15, i32::MAX, -10);
        assert_eq!(deleted.line, 10);
        assert!(deleted.cleared);

        let mut below = entry_at(20);
        adjust_entry_line(&mut below, 5, 15, 3, -4);
        assert_eq!(below.line, 16);

        let mut above = entry_at(2);
        adjust_entry_line(&mut above, 5, 15, 3, -4);
        assert_eq!(above.line, 2);
    }
}
