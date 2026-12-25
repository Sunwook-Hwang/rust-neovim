//! Track which argument each window displays, including alternate names of one file.
use super::{Host, current_list, list_of};
use crate::allocation::reovim_xfree;
use core::ffi::c_void;
use reovim_base::arena::TabpageId;
use reovim_features::ex_command::ExCommand;
use reovim_state::typed_refs::{LiveBuffer, LiveWindow, LiveWindowMut, buf, win};

fn matches_buffer_live(list: &super::ArgList, index: i32, buf: LiveBuffer<'_>, h: &Host) -> bool {
    let Some(item) = list.get(index) else {
        return false;
    };
    if buf.number() == item.buf_number() {
        return true;
    }
    let name = buf.read(buf::FULL_NAME);
    // SAFETY: `entry_name(item)` and non-null `name` are NUL-terminated path pointers on the editor main thread.
    !name.is_null()
        && unsafe { (h.full_compare)(super::entry_name(item), name, true, true) & 1 != 0 }
}

pub(super) fn matches_buffer(
    list: *mut super::ArgList,
    index: i32,
    buf: *mut c_void,
    h: &Host,
) -> bool {
    // SAFETY: `list` and `buf` are valid main-thread arglist/buffer references.
    unsafe { list.as_ref().zip(LiveBuffer::from_raw(buf)) }
        .is_some_and(|(l, b)| matches_buffer_live(l, index, b, h))
}

fn editing_index_live(win: LiveWindow<'_>, h: &Host) -> bool {
    win.buffer()
        .and_then(|b| {
            super::with_window_list(win, |l| {
                matches_buffer_live(l, win.read(win::ARG_INDEX), b, h)
            })
        })
        .unwrap_or(false)
}

pub(crate) fn reovim_arglist_editing_index_default(win: *mut c_void) -> bool {
    LiveWindow::find(win).is_some_and(|w| editing_index_live(w, super::retired::state_host()))
}

pub(crate) fn reovim_arglist_check_index_default(win: *mut c_void) {
    let h = super::retired::state_host();
    let Some(live_win) = LiveWindow::find(win) else {
        return;
    };
    // SAFETY: `LiveWindow::find` verified `win` is a live window in the window store on the editor main thread.
    let Some((mut live_win_mut, count)) = unsafe { LiveWindowMut::from_raw(live_win.as_ptr()) }
        .zip(super::with_window_list(live_win, super::ArgList::len))
    else {
        return;
    };
    let list = list_of(live_win);
    let index = live_win.read(win::ARG_INDEX);
    let invalid = count > 1 && !editing_index_live(live_win, h);
    live_win_mut.write(win::ARG_IDX_INVALID, i32::from(invalid));
    if list != h.global {
        return;
    }
    if invalid {
        if index != count - 1
            && !reovim_base::editor_globals::arg_had_last()
            && count > 0
            && index < count
            && let Some(buf) = live_win.buffer()
            && super::with_window_list(live_win, |al| matches_buffer_live(al, count - 1, buf, h))
                .unwrap_or(false)
        {
            reovim_base::editor_globals::set_arg_had_last(true);
        }
    } else if index == count - 1 {
        reovim_base::editor_globals::set_arg_had_last(true);
    }
}

pub(super) fn reovim_arglist_check_indices(h: &Host) {
    use crate::value::window::host;
    let cur_tab = reovim_base::live_state::current_tab();
    let cur_list = current_list(h);
    for tp in TabpageId::all() {
        if Some(tp) == cur_tab {
            for win in host::windows_live_iter() {
                if list_of(win) == cur_list {
                    reovim_arglist_check_index_default(win.as_ptr());
                }
            }
        } else {
            for win in core::iter::successors(tp.first_win(), |w| w.next()) {
                if list_of(win) == cur_list {
                    reovim_arglist_check_index_default(win.as_ptr());
                }
            }
        }
    }
}

pub(super) fn delete_range(first: i32, end: i32, h: &Host) {
    // SAFETY: Caller guarantees `0 <= first <= end <= list.len()`.
    unsafe {
        let list = &mut *current_list(h);
        let first_u = first as usize;
        let end_u = end as usize;
        let entries = list.entries_mut();
        for item in &entries[first_u..end_u] {
            reovim_xfree(item.name.cast());
        }
        let len_u = entries.len();
        if end_u < len_u {
            entries.copy_within(end_u..len_u, first_u);
        }
        list.entries.len -= end - first;
    }
}

pub(super) fn reovim_arglist_dedupe(h: &Host) {
    // SAFETY: Editor main thread owns the current argument list and window.
    unsafe {
        let mut i = 0;
        while i < (*current_list(h)).entries.len {
            let first = crate::paths::native::full_name(
                (*current_list(h)).entries()[i as usize].name,
                false,
            );
            let mut j = i + 1;
            while j < (*current_list(h)).entries.len {
                let second = crate::paths::native::full_name(
                    (*current_list(h)).entries()[j as usize].name,
                    false,
                );
                let duplicate = crate::paths::native::fnamecmp(first, second) == 0;
                reovim_xfree(second.cast());
                if duplicate {
                    delete_range(j, j + 1, h);
                    let index = reovim_state::typed_refs::WindowRef::from_raw_unchecked(
                        *crate::value::window::host::current_win(),
                    )
                    .field(reovim_state::typed_refs::win::ARG_INDEX);
                    if *index == j {
                        *index = i;
                    } else if *index > j {
                        *index -= 1;
                    }
                } else {
                    j += 1;
                }
            }
            reovim_xfree(first.cast());
            i += 1;
        }
    }
}
pub(crate) fn reovim_ex_argdedupe(_e: &mut ExCommand<'_>) {
    reovim_arglist_dedupe(super::retired::state_host());
}
