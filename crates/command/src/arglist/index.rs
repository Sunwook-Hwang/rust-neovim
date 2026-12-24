//! Track which argument each window displays, including alternate names of one file.
use super::{Host, current_list, list_of, retired};
use crate::allocation::reovim_xfree;
use crate::options::{field, load};
use core::{ffi::c_void, ptr};
use reovim_base::arena::TabpageId;
use reovim_features::ex_command::ExCommand;

pub(super) fn matches_buffer(
    list: *mut super::ArgList,
    index: i32,
    buf: *mut c_void,
    h: &Host,
) -> bool {
    // SAFETY: `list`, `index`, and `buf` are valid main-thread arglist/buffer references.
    unsafe {
        let item = &(*list).entries()[index as usize];
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
            .read(reovim_state::typed_refs::buf::NUMBER)
            == item.number
        {
            return true;
        }
        let name = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
            .read(reovim_state::typed_refs::buf::FULL_NAME);
        !name.is_null() && (h.full_compare)(super::entry_name(item), name, true, true) & 1 != 0
    }
}

pub(crate) fn reovim_arglist_editing_index_default(win: *mut c_void) -> bool {
    // SAFETY: Caller passes a valid `win_T*` on the editor main thread.
    unsafe {
        let h = super::retired::state_host();
        let Some(live_win) = reovim_state::typed_refs::LiveWindow::from_raw(win) else {
            return false;
        };
        let list = list_of(live_win);
        let index = live_win.read(reovim_state::typed_refs::win::ARG_INDEX);
        (0..(*list).len()).contains(&index)
            && matches_buffer(
                list,
                index,
                live_win.read(reovim_state::typed_refs::win::BUFFER).cast(),
                h,
            )
    }
}

pub(crate) fn reovim_arglist_check_index_default(win: *mut c_void) {
    // SAFETY: Caller passes a valid `win_T*` on the editor main thread.
    unsafe {
        let h = super::retired::state_host();
        let Some(live_win) = reovim_state::typed_refs::LiveWindow::from_raw(win) else {
            return;
        };
        let list = list_of(live_win);
        let count = (*list).len();
        let index = live_win.read(reovim_state::typed_refs::win::ARG_INDEX);
        let invalid = count > 1 && !reovim_arglist_editing_index_default(win);
        *field(win, h.win_index_invalid) = i32::from(invalid);
        if list != h.global {
            return;
        }
        if invalid {
            if index != count - 1
                && !reovim_base::editor_globals::arg_had_last()
                && count > 0
                && index < count
                && matches_buffer(
                    list,
                    count - 1,
                    reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                        .read(reovim_state::typed_refs::win::BUFFER)
                        .cast(),
                    h,
                )
            {
                reovim_base::editor_globals::set_arg_had_last(true);
            }
        } else if index == count - 1 {
            reovim_base::editor_globals::set_arg_had_last(true);
        }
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
