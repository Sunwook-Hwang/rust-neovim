//! Track which argument each window displays, including alternate names of one file.
use super::{Host, current_list, entry, list_of, reovim_arglist_name};
use crate::allocation::reovim_xfree;
use crate::options::{field, load};
use core::{ffi::c_void, ptr};

pub(super) unsafe fn matches_buffer(
    list: *mut super::ArgList,
    index: i32,
    buf: *mut c_void,
    h: &Host,
) -> bool {
    unsafe {
        let item = entry(list, index);
        if reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
            .read(reovim_state::typed_refs::buf::NUMBER)
            == (*item).number
        {
            return true;
        }
        let name = reovim_state::typed_refs::BufferRef::from_raw_unchecked(buf)
            .read(reovim_state::typed_refs::buf::FULL_NAME);
        !name.is_null() && (h.full_compare)(reovim_arglist_name(item, h), name, true, true) & 1 != 0
    }
}

pub(super) unsafe fn reovim_arglist_editing_index(win: *mut c_void, h: &Host) -> bool {
    unsafe {
        let list = list_of(win, h);
        let index = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::ARG_INDEX);
        (0..(*list).entries.len).contains(&index)
            && matches_buffer(
                list,
                index,
                reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::BUFFER)
                    .cast(),
                h,
            )
    }
}

pub(super) unsafe fn reovim_arglist_check_index(win: *mut c_void, h: &Host) {
    unsafe {
        let list = list_of(win, h);
        let count = (*list).entries.len;
        let index = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
            .read(reovim_state::typed_refs::win::ARG_INDEX);
        let invalid = count > 1 && !reovim_arglist_editing_index(win, h);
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

pub(super) unsafe extern "C" fn reovim_arglist_check_indices(h: &Host) {
    unsafe {
        let mut tp = *crate::value::window::host::first_tab();
        while !tp.is_null() {
            let mut win: *mut c_void = if tp == *crate::value::window::host::current_tab() {
                *crate::value::window::host::first_win()
            } else {
                reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tp)
                    .read(reovim_state::typed_refs::tab::FIRST)
                    .cast()
            };
            while !win.is_null() {
                if list_of(win, h) == current_list(h) {
                    reovim_arglist_check_index(win, h);
                }
                win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            tp = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tp)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
    }
}

pub(super) unsafe fn delete_range(first: i32, end: i32, h: &Host) {
    unsafe {
        let list = current_list(h);
        for i in first..end {
            reovim_xfree((*entry(list, i)).name.cast());
        }
        ptr::copy(
            entry(list, end),
            entry(list, first),
            ((*list).entries.len - end) as usize,
        );
        (*list).entries.len -= end - first;
    }
}

pub(super) unsafe fn reovim_arglist_dedupe(h: &Host) {
    unsafe {
        let mut i = 0;
        while i < (*current_list(h)).entries.len {
            let first = crate::paths::native::full_name((*entry(current_list(h), i)).name, false);
            let mut j = i + 1;
            while j < (*current_list(h)).entries.len {
                let second =
                    crate::paths::native::full_name((*entry(current_list(h), j)).name, false);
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
