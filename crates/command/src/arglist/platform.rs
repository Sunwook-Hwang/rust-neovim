//! Non-Unix startup expansion and Windows shellslash option changes.
use super::{Host, entry, list_of, retired};
use crate::{
    allocation::{reovim_xmalloc, reovim_xstrdup},
    options::load,
};
use core::{ffi::c_void, ptr};

pub(crate) fn reovim_arglist_expand_startup(
    numbers: *const i32,
    number_count: i32,
    suffixes: *mut *mut u8,
    empty: *mut u8,
    h: &Host,
) {
    // SAFETY: Startup arglist and `suffixes` option pointer are live on the editor main thread.
    unsafe {
        let saved = *suffixes;
        let global = h.global;
        let old =
            reovim_xmalloc(size_of::<*mut u8>() * (*global).entries.len as usize).cast::<*mut u8>();
        *suffixes = empty;
        for i in 0..(*global).entries.len {
            *old.add(i as usize) = reovim_xstrdup((*entry(global, i)).name);
        }
        let count = (*global).entries.len;
        let mut expanded = ptr::null_mut();
        let mut n = 0;
        if crate::paths::native::expand_wildcards(
            count,
            old,
            &mut n,
            &mut expanded,
            2 | 4 | 8 | 0x200,
        ) != 0
            && n > 0
        {
            retired::alist_set(global, n, expanded, 1, numbers, number_count);
            crate::paths::native::free_wild(count, old);
        }
        *suffixes = saved;
    }
}

fn adjust_list(list: *mut super::ArgList, adjust: unsafe extern "C" fn(*mut u8)) {
    // SAFETY: `list` is a live `ArgList` with initialized entries on the editor main thread.
    unsafe {
        for i in 0..(*list).entries.len {
            let name = (*entry(list, i)).name;
            if !name.is_null() {
                adjust(name);
            }
        }
    }
}

pub(crate) fn reovim_arglist_adjust_slashes(h: &Host) {
    // SAFETY: Main-thread tab/window lists and arglist entries are valid.
    unsafe {
        let Some(adjust) = h.adjust_slashes else {
            return;
        };
        adjust_list(h.global, adjust);
        let mut tab = *crate::value::window::host::first_tab();
        while !tab.is_null() {
            let mut win: *mut c_void = if tab == *crate::value::window::host::current_tab() {
                *crate::value::window::host::first_win()
            } else {
                reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                    .read(reovim_state::typed_refs::tab::FIRST)
                    .cast()
            };
            while !win.is_null() {
                let list = list_of(win, h);
                if list != h.global {
                    adjust_list(list, adjust);
                }
                win = reovim_state::typed_refs::WindowRef::from_raw_unchecked(win)
                    .read(reovim_state::typed_refs::win::NEXT)
                    .cast();
            }
            tab = reovim_state::typed_refs::TabpageRef::from_raw_unchecked(tab)
                .read(reovim_state::typed_refs::tab::NEXT)
                .cast();
        }
    }
}
