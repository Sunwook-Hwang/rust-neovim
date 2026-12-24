//! Non-Unix startup expansion and Windows shellslash option changes.
use super::{Host, list_of, retired};
use crate::{
    allocation::{reovim_xmalloc, reovim_xstrdup},
    options::load,
};
use core::{ffi::c_void, ptr};
use reovim_base::arena::TabpageId;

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
        for (i, item) in (*global).entries().iter().enumerate() {
            *old.add(i) = reovim_xstrdup(item.name);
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

fn adjust_list(list: *mut super::ArgList, adjust: fn(*mut u8)) {
    // SAFETY: `list` is a live `ArgList` with initialized entries on the editor main thread.
    unsafe {
        for item in (*list).entries() {
            if !item.name.is_null() {
                adjust(item.name);
            }
        }
    }
}

pub(crate) fn reovim_arglist_adjust_slashes(h: &Host) {
    use crate::value::window::host;
    let Some(adjust) = h.adjust_slashes else {
        return;
    };
    adjust_list(h.global, adjust);
    let cur_tab = reovim_base::live_state::current_tab();
    for tp in TabpageId::all() {
        if Some(tp) == cur_tab {
            for win in host::windows_live_iter() {
                let list = list_of(win);
                if list != h.global {
                    adjust_list(list, adjust);
                }
            }
        } else {
            for win in core::iter::successors(tp.first_win(), |w| w.next()) {
                let list = list_of(win);
                if list != h.global {
                    adjust_list(list, adjust);
                }
            }
        }
    }
}
